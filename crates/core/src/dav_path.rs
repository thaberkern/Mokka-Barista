//! Percent-encoding of WebDAV paths (RFC 4918 / RFC 3986).
//!
//! Clients send request paths and `Destination` headers percent-encoded and
//! expect `<D:href>` values in `PROPFIND` responses to be encoded the same way.
//! Paths are always handled segment by segment so that an encoded slash
//! (`%2F`) can never turn into a path separator.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// Characters left as-is inside a path segment: RFC 3986 unreserved characters
/// plus the sub-delimiters and `:`/`@` that are allowed in `pchar`.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b':')
    .remove(b'@');

/// Why an encoded path could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// A segment does not decode to valid UTF-8.
    InvalidUtf8,
    /// A segment contains an encoded `/` or `\0`.
    ForbiddenChar,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::InvalidUtf8 => f.write_str("path is not valid UTF-8"),
            DecodeError::ForbiddenChar => f.write_str("encoded slash or null byte in path"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Percent-encodes a single path segment (a file or folder name).
pub fn encode_segment(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT).to_string()
}

/// Percent-encodes every segment of a `/`-separated path; slashes are kept.
pub fn encode_path(path: &str) -> String {
    path.split('/').map(encode_segment).collect::<Vec<_>>().join("/")
}

/// Decodes every segment of a percent-encoded, `/`-separated path.
///
/// Rejects segments that decode to something containing `/` or `\0`, so the
/// number and boundaries of segments are the same before and after decoding.
/// Traversal (`..`) is left to the caller's path normalization.
pub fn decode_path(path: &str) -> Result<String, DecodeError> {
    let mut out = Vec::new();
    for segment in path.split('/') {
        let decoded = percent_decode_str(segment)
            .decode_utf8()
            .map_err(|_| DecodeError::InvalidUtf8)?;
        if decoded.contains('/') || decoded.contains('\0') {
            return Err(DecodeError::ForbiddenChar);
        }
        out.push(decoded.into_owned());
    }
    Ok(out.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_spaces_umlauts_and_reserved_characters() {
        let path = "/Team Docs/Cold brew ä #1 (50%?).txt";
        let encoded = encode_path(path);
        assert_eq!(encoded, "/Team%20Docs/Cold%20brew%20%C3%A4%20%231%20(50%25%3F).txt");
        assert_eq!(decode_path(&encoded).unwrap(), path);
    }

    #[test]
    fn plain_paths_are_unchanged() {
        assert_eq!(encode_path("/a/b-c_d.txt"), "/a/b-c_d.txt");
        assert_eq!(decode_path("/a/b-c_d.txt").unwrap(), "/a/b-c_d.txt");
    }

    #[test]
    fn rejects_encoded_slash_null_and_invalid_utf8() {
        assert_eq!(decode_path("/a%2Fb"), Err(DecodeError::ForbiddenChar));
        assert_eq!(decode_path("/a%2fb"), Err(DecodeError::ForbiddenChar));
        assert_eq!(decode_path("/a%00b"), Err(DecodeError::ForbiddenChar));
        assert_eq!(decode_path("/a%FFb"), Err(DecodeError::InvalidUtf8));
    }

    #[test]
    fn encoded_dot_segments_decode_to_dots() {
        // Callers must normalize afterwards; normalization rejects `..`.
        assert_eq!(decode_path("/%2e%2e/x").unwrap(), "/../x");
    }
}
