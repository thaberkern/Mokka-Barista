# Troubleshooting

## Collabora Online Fails to Load

- **Iframe blocked by CSP:** Verify `COLLABORA_FRAME_ANCESTORS` matches the exact public scheme and hostname of `crema` (e.g. `https://cloud.example.com`).
- **WebSocket errors behind Nginx:** Ensure `/cool/(.*)/ws$` and `/cool/adminws` forward `Upgrade` and `Connection "Upgrade"` headers (see [Reverse Proxy & HTTPS](/operator/reverse-proxy)).
- **WOPI connection refused:** Check that `WOPI_SRC_URL` is reachable from inside the `collabora` container (default `http://boiler:8080`).

## Out-of-Memory During Docker Build

Compiling the Rust workspace requires roughly **4 GB of RAM**. If `docker compose up --build` fails with exit code `137`:

- Build services one at a time:
  ```bash
  docker compose build boiler
  docker compose build crema
  docker compose build ristretto
  docker compose build cupping
  docker compose up -d
  ```
- Or add swap space on smaller VPS instances.

## Search Index or OCR Not Picking Up Files

- Open `/admin` and check the **Search Index** card (`indexed`, `queued`, `failed`, `OCR: on/off`).
- Inspect `cupping` logs:
  ```bash
  docker compose logs -f cupping
  ```
- Remember that `cupping` processes files asynchronously with `EXTRACT_WORKERS=1` and `nice -n 10`. Large initial photo or PDF libraries index gradually without starving `boiler` or `crema`.

## Large Uploads Fail Behind Nginx

Ensure `client_max_body_size 0;` and `proxy_request_buffering off;` are set on both the `crema` and `boiler` server blocks so TUS chunks stream directly without hitting Nginx's default 1 MB limit.

## Checking Container Health

```bash
docker compose ps
./scripts/smoke_compose.sh
```
