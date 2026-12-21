import io
import os
import threading
import time
from pathlib import Path
from typing import Optional

import numpy as np
import onnxruntime as ort
from fastapi import FastAPI, HTTPException, Request
from huggingface_hub import hf_hub_download
from PIL import Image
from pydantic import BaseModel
from tokenizers import Tokenizer
import uvicorn

MAX_IMAGE_BYTES = 2 * 1024 * 1024

PRESETS = {
    "small": {
        "repo": "onnx-community/siglip2-base-patch16-224",
        "model_id": "siglip2-base-patch16-224-int8",
        "vision_file": "onnx/vision_model_int8.onnx",
        "text_file": "onnx/text_model_int8.onnx",
        "image_size": 224,
        "max_len": 64,
        "dim": 768,
    },
    "base": {
        "repo": "onnx-community/siglip2-base-patch16-384",
        "model_id": "siglip2-base-patch16-384-int8",
        "vision_file": "onnx/vision_model_int8.onnx",
        "text_file": "onnx/text_model_int8.onnx",
        "image_size": 384,
        "max_len": 64,
        "dim": 768,
    },
}


def read_rss_bytes() -> int:
    try:
        with open("/proc/self/statm", "r", encoding="utf-8") as fh:
            parts = fh.read().split()
            if len(parts) >= 2:
                return int(parts[1]) * os.sysconf("SC_PAGE_SIZE")
    except Exception:
        pass
    return 0


class GraderRuntime:
    def __init__(self) -> None:
        preset_name = os.environ.get("GRADER_MODEL", "small").strip().lower()
        if preset_name not in PRESETS:
            preset_name = "small"
        self.preset = preset_name
        cfg = PRESETS[preset_name]
        self.repo = os.environ.get("GRADER_HF_REPO", "").strip() or cfg["repo"]
        self.model_id = cfg["model_id"]
        self.vision_file = cfg["vision_file"]
        self.text_file = cfg["text_file"]
        self.image_size = cfg["image_size"]
        self.max_len = cfg["max_len"]
        self.dim = cfg["dim"]
        self.model_dir = Path(os.environ.get("MODEL_DIR", "/var/lib/mokkabarista/grader"))
        self.threads = max(1, int(os.environ.get("OMP_NUM_THREADS", "1")))

        self.started_at = time.time()
        self.ready = False
        self.images_embedded = 0
        self.text_queries = 0
        self.errors = 0
        self.last_error: Optional[str] = None

        self._lock = threading.Lock()
        self._vision_sess: Optional[ort.InferenceSession] = None
        self._text_sess: Optional[ort.InferenceSession] = None
        self._tokenizer: Optional[Tokenizer] = None

    def load_background(self) -> None:
        threading.Thread(target=self._load, daemon=True).start()

    def _load(self) -> None:
        try:
            self.model_dir.mkdir(parents=True, exist_ok=True)
            cache_dir = str(self.model_dir)
            tok_path = hf_hub_download(self.repo, "tokenizer.json", cache_dir=cache_dir)
            vis_path = hf_hub_download(self.repo, self.vision_file, cache_dir=cache_dir)
            txt_path = hf_hub_download(self.repo, self.text_file, cache_dir=cache_dir)

            opts = ort.SessionOptions()
            opts.intra_op_num_threads = self.threads
            opts.inter_op_num_threads = 1
            opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL

            tokenizer = Tokenizer.from_file(tok_path)
            tokenizer.enable_truncation(max_length=self.max_len)
            tokenizer.enable_padding(length=self.max_len, pad_id=0)

            vision_sess = ort.InferenceSession(vis_path, sess_options=opts, providers=["CPUExecutionProvider"])
            text_sess = ort.InferenceSession(txt_path, sess_options=opts, providers=["CPUExecutionProvider"])

            with self._lock:
                self._tokenizer = tokenizer
                self._vision_sess = vision_sess
                self._text_sess = text_sess
                self.ready = True
                self.last_error = None
        except Exception as exc:
            self.errors += 1
            self.last_error = str(exc)[:400]
            self.ready = False

    def embed_image(self, raw_bytes: bytes) -> list[float]:
        if not self.ready or self._vision_sess is None:
            raise HTTPException(status_code=503, detail="Model is not ready yet")
        try:
            img = Image.open(io.BytesIO(raw_bytes)).convert("RGB")
            img = img.resize((self.image_size, self.image_size), Image.Resampling.BICUBIC)
            arr = np.asarray(img, dtype=np.float32) / 255.0
            arr = (arr - 0.5) / 0.5
            arr = np.transpose(arr, (2, 0, 1))[None, ...]

            inp_name = self._vision_sess.get_inputs()[0].name
            outputs = self._vision_sess.run(None, {inp_name: arr})
            vec = self._pick_embedding(outputs)
            self.images_embedded += 1
            return vec
        except HTTPException:
            raise
        except Exception as exc:
            self.errors += 1
            self.last_error = str(exc)[:400]
            raise HTTPException(status_code=400, detail=f"Image embedding failed: {exc}")

    def embed_text(self, text: str) -> list[float]:
        if not self.ready or self._text_sess is None or self._tokenizer is None:
            raise HTTPException(status_code=503, detail="Model is not ready yet")
        clean = text.strip().lower()
        if not clean:
            raise HTTPException(status_code=400, detail="Empty text")
        try:
            enc = self._tokenizer.encode(clean)
            ids = np.array([enc.ids], dtype=np.int64)
            mask = np.array([enc.attention_mask], dtype=np.int64)

            feeds = {}
            for inp in self._text_sess.get_inputs():
                if "mask" in inp.name:
                    feeds[inp.name] = mask
                else:
                    feeds[inp.name] = ids
            outputs = self._text_sess.run(None, feeds)
            vec = self._pick_embedding(outputs)
            self.text_queries += 1
            return vec
        except HTTPException:
            raise
        except Exception as exc:
            self.errors += 1
            self.last_error = str(exc)[:400]
            raise HTTPException(status_code=500, detail=f"Text embedding failed: {exc}")

    def _pick_embedding(self, outputs: list[np.ndarray]) -> list[float]:
        # Prefer 2D pooled output [1, dim]; fallback to mean-pooled 3D output.
        vec = None
        for out in outputs:
            if out.ndim == 2 and out.shape[0] == 1:
                vec = out[0].astype(np.float32)
                break
        if vec is None:
            out = outputs[0]
            vec = out[0].mean(axis=0).astype(np.float32) if out.ndim == 3 else out.reshape(-1).astype(np.float32)
        norm = float(np.linalg.norm(vec))
        if norm > 1e-12:
            vec = vec / norm
        self.dim = int(vec.shape[0])
        return vec.tolist()


runtime = GraderRuntime()
app = FastAPI(title="Mokka Barista Grader")


@app.on_event("startup")
def on_startup() -> None:
    runtime.load_background()


class TextRequest(BaseModel):
    text: str


@app.get("/healthz")
def healthz() -> dict:
    return {
        "status": "ok" if runtime.ready else "loading",
        "model": runtime.model_id,
        "preset": runtime.preset,
        "dim": runtime.dim,
        "ready": runtime.ready,
    }


@app.get("/status")
def status() -> dict:
    return {
        "ready": runtime.ready,
        "model": runtime.model_id,
        "preset": runtime.preset,
        "dim": runtime.dim,
        "uptime_secs": int(time.time() - runtime.started_at),
        "rss_bytes": read_rss_bytes(),
        "images_embedded": runtime.images_embedded,
        "text_queries": runtime.text_queries,
        "errors": runtime.errors,
        "last_error": runtime.last_error,
    }


@app.post("/embed/image")
async def embed_image(request: Request) -> dict:
    body = await request.body()
    if not body:
        raise HTTPException(status_code=400, detail="Empty image body")
    if len(body) > MAX_IMAGE_BYTES:
        raise HTTPException(status_code=413, detail="Image exceeds 2 MB limit")
    vec = runtime.embed_image(body)
    return {"model": runtime.model_id, "dim": len(vec), "vector": vec}


@app.post("/embed/text")
def embed_text(req: TextRequest) -> dict:
    vec = runtime.embed_text(req.text)
    return {"model": runtime.model_id, "dim": len(vec), "vector": vec}


if __name__ == "__main__":
    bind = os.environ.get("BIND_ADDR", "0.0.0.0:8083")
    host, _, port_str = bind.rpartition(":")
    uvicorn.run(app, host=host or "0.0.0.0", port=int(port_str or "8083"))
