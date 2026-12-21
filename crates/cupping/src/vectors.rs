use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub fn normalize_l2(v: &mut [f32]) {
    let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-12 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
}

pub fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 255 {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let unbiased = exp - 127 + 15;
    if unbiased >= 31 {
        return sign | 0x7c00;
    }
    if unbiased <= 0 {
        if unbiased < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (14 - unbiased);
        return sign | (m as u16);
    }
    sign | ((unbiased as u16) << 10) | ((mant >> 13) as u16)
}

pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let mant = (bits & 0x03ff) as u32;
    let out = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = -14i32;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03ff;
            sign | (((e + 127) as u32) << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | 0x7f80_0000 | (mant << 13)
    } else {
        sign | (((exp - 15 + 127) as u32) << 23) | (mant << 13)
    };
    f32::from_bits(out)
}

pub fn encode_f16_vec(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 2);
    for &x in v {
        out.extend_from_slice(&f32_to_f16(x).to_le_bytes());
    }
    out
}

pub fn decode_f16_vec(bytes: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let bits = u16::from_le_bytes([chunk[0], chunk[1]]);
        out.push(f16_to_f32(bits));
    }
    out
}

#[derive(Clone, Default)]
pub struct VectorStore {
    inner: Arc<RwLock<HashMap<String, Vec<f32>>>>,
}

impl VectorStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&self, node_id: String, mut vec: Vec<f32>) {
        normalize_l2(&mut vec);
        let mut map = self.inner.write().unwrap_or_else(|e| e.into_inner());
        map.insert(node_id, vec);
    }

    pub fn remove(&self, node_id: &str) {
        let mut map = self.inner.write().unwrap_or_else(|e| e.into_inner());
        map.remove(node_id);
    }

    pub fn clear(&self) {
        let mut map = self.inner.write().unwrap_or_else(|e| e.into_inner());
        map.clear();
    }

    pub fn get(&self, node_id: &str) -> Option<Vec<f32>> {
        let map = self.inner.read().unwrap_or_else(|e| e.into_inner());
        map.get(node_id).cloned()
    }

    pub fn len(&self) -> usize {
        let map = self.inner.read().unwrap_or_else(|e| e.into_inner());
        map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn search(
        &self,
        query: &[f32],
        min_score: f32,
        limit: usize,
        exclude_node_id: Option<&str>,
    ) -> Vec<(String, f32)> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut q = query.to_vec();
        normalize_l2(&mut q);

        let map = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let mut scored: Vec<(String, f32)> = map
            .iter()
            .filter(|(id, _)| exclude_node_id != Some(id.as_str()))
            .filter_map(|(id, vec)| {
                let s = dot_product(&q, vec);
                if s >= min_score {
                    Some((id.clone(), s))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.truncate(limit);
        scored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_roundtrip_and_vector_search_work() {
        let orig = vec![0.5f32, -0.25, 0.0, 0.8660254, -1.0];
        let encoded = encode_f16_vec(&orig);
        assert_eq!(encoded.len(), orig.len() * 2);
        let decoded = decode_f16_vec(&encoded);
        for (a, b) in orig.iter().zip(decoded.iter()) {
            assert!((a - b).abs() < 0.002, "{a} vs {b}");
        }

        let store = VectorStore::new();
        store.upsert("dog".to_string(), vec![1.0, 0.0, 0.0]);
        store.upsert("cat".to_string(), vec![0.8, 0.6, 0.0]);
        store.upsert("car".to_string(), vec![0.0, 0.0, 1.0]);

        let hits = store.search(&[1.0, 0.0, 0.0], 0.5, 10, None);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "dog");
        assert_eq!(hits[1].0, "cat");

        let similar = store.search(&[1.0, 0.0, 0.0], 0.5, 10, Some("dog"));
        assert_eq!(similar.len(), 1);
        assert_eq!(similar[0].0, "cat");
    }
}
