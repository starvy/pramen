//! What a downloaded file is, told by its content: servers often declare the wrong type.

/// File name extensions of the images that are accepted.
pub(crate) const EXTENSIONS: [&str; 5] = ["jpg", "png", "tif", "webp", "jp2"];

/// The extension for an image, or `None` if it is something else.
pub(crate) fn extension(bytes: &[u8]) -> Option<&'static str> {
    const STARTS: [(&[u8], &str); 7] = [
        (b"\xFF\xD8\xFF", "jpg"),
        (b"\x89PNG\r\n\x1A\n", "png"),
        (b"II*\0", "tif"),
        (b"MM\0*", "tif"),
        // BigTIFF.
        (b"II+\0", "tif"),
        (b"MM\0+", "tif"),
        (b"\0\0\0\x0CjP  \r\n\x87\n", "jp2"),
    ];
    // The size of the file stands between the two marks.
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some("webp");
    }
    let (_, extension) = STARTS.iter().find(|(start, _)| bytes.starts_with(start))?;
    Some(extension)
}

/// Whether the end is there, for the formats that mark it. Some scanners add padding after it.
pub(crate) fn is_complete(bytes: &[u8]) -> bool {
    let tail = &bytes[bytes.len().saturating_sub(4096)..];
    let has = |mark: &[u8]| tail.windows(mark.len()).any(|w| w == mark);
    match extension(bytes) {
        Some("jpg") => has(&[0xFF, 0xD9]),
        Some("png") => has(b"IEND"),
        _ => true,
    }
}

/// Web pages, however they are declared.
pub(crate) fn is_markup(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    text.trim_ascii_start().first() == Some(&b'<')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_told_by_content() {
        for (bytes, expected) in [
            (&b"\xFF\xD8\xFF\xE0"[..], Some("jpg")),
            (b"\x89PNG\r\n\x1A\n", Some("png")),
            (b"II*\0", Some("tif")),
            (b"MM\0*", Some("tif")),
            (b"RIFF\x10\0\0\0WEBPVP8 ", Some("webp")),
            (b"\0\0\0\x0CjP  \r\n\x87\n", Some("jp2")),
            (b"GIF89a", None),
            (b"{\"error\": 1}", None),
            (b"", None),
        ] {
            assert_eq!(extension(bytes), expected, "{bytes:?}");
        }
        assert!(is_markup(b"\xEF\xBB\xBF\n <!doctype html>"));
        assert!(!is_markup(b"\xFF\xD8\xFF<"));
    }
}
