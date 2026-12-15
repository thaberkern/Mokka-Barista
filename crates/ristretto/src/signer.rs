use base64::{Engine as _, engine::general_purpose::URL_SAFE};
use hmac::{Hmac, Mac};
use sha1::Sha1;

type HmacSha1 = Hmac<Sha1>;

/// Signs an imagor/Thumbor path using HMAC-SHA1 and URL-safe Base64.
/// Returns `"unsafe"` when `secret` is empty.
pub fn sign_imagor_path(secret: &str, path: &str) -> String {
    if secret.is_empty() {
        return "unsafe".to_string();
    }
    let trimmed = path.trim_start_matches('/');
    let mut mac = HmacSha1::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(trimmed.as_bytes());
    let result = mac.finalize().into_bytes();
    URL_SAFE.encode(result)
}

pub fn build_imagor_url(
    imagor_base: &str,
    secret: &str,
    width: u32,
    height: u32,
    format: &str,
    source_url: &str,
) -> String {
    let encoded_src = urlencoding::encode(source_url);
    let path = format!("fit-in/{width}x{height}/filters:format({format})/{encoded_src}");
    let sig = sign_imagor_path(secret, &path);
    format!("{}/{sig}/{path}", imagor_base.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_secret_uses_unsafe() {
        assert_eq!(sign_imagor_path("", "100x100/img.png"), "unsafe");
    }

    #[test]
    fn hmac_sha1_signature_is_deterministic_and_url_safe() {
        let sig1 = sign_imagor_path("dev-secret", "fit-in/256x256/filters:format(webp)/a.png");
        let sig2 = sign_imagor_path("dev-secret", "/fit-in/256x256/filters:format(webp)/a.png");
        assert_eq!(sig1, sig2);
        assert!(!sig1.contains('+'));
        assert!(!sig1.contains('/'));
        assert!(!sig1.is_empty());
    }
}
