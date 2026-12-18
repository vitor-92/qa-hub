//! Rules for evidence files: which kinds are accepted, how a kind is
//! recognised, and how an uploaded file name is made safe to store and send
//! back in a header.
//!
//! The kind is decided from the file's own bytes ("magic bytes"), never from
//! the name or the `Content-Type` the client sent: a page saved as
//! `screenshot.png` is still HTML, and it must not come back from the API
//! labelled as anything a browser would render as a page.

use serde::Serialize;
use utoipa::ToSchema;

/// The kinds of evidence the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Pdf,
    Mp4,
    Webm,
    /// A zip archive, such as a Playwright trace.
    Zip,
    Json,
    /// UTF-8 text: logs, console output, HAR excerpts.
    Text,
}

impl EvidenceKind {
    /// The content type stored with the file and sent on download.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
            Self::Pdf => "application/pdf",
            Self::Mp4 => "video/mp4",
            Self::Webm => "video/webm",
            Self::Zip => "application/zip",
            Self::Json => "application/json",
            Self::Text => "text/plain; charset=utf-8",
        }
    }

    /// The kind stored under a content type, for rows written earlier.
    #[must_use]
    pub fn from_content_type(content_type: &str) -> Option<Self> {
        ALL_KINDS
            .into_iter()
            .find(|kind| kind.content_type() == content_type)
    }

    /// Extension used when a file arrives without a usable name.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Pdf => "pdf",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
            Self::Zip => "zip",
            Self::Json => "json",
            Self::Text => "txt",
        }
    }

    /// Images are shown inline (thumbnails, the lightbox); everything else
    /// downloads as an attachment.
    #[must_use]
    pub const fn is_image(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Gif | Self::Webp)
    }
}

const ALL_KINDS: [EvidenceKind; 10] = [
    EvidenceKind::Png,
    EvidenceKind::Jpeg,
    EvidenceKind::Gif,
    EvidenceKind::Webp,
    EvidenceKind::Pdf,
    EvidenceKind::Mp4,
    EvidenceKind::Webm,
    EvidenceKind::Zip,
    EvidenceKind::Json,
    EvidenceKind::Text,
];

/// Recognises the file from its first bytes. Binary formats are matched by
/// signature; anything else is accepted only when it is entirely valid UTF-8
/// without NUL or other control characters (tabs, line breaks, form feeds
/// and the escape of ANSI colours aside), and called JSON when it parses as
/// a JSON object or array. Returns `None` for everything else: executables,
/// archives other than zip, office files, SVG is text and served as such.
#[must_use]
pub fn sniff(bytes: &[u8]) -> Option<EvidenceKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(EvidenceKind::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(EvidenceKind::Jpeg);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(EvidenceKind::Gif);
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(EvidenceKind::Webp);
    }
    if bytes.starts_with(b"%PDF-") {
        return Some(EvidenceKind::Pdf);
    }
    // ISO base media: a box size, then "ftyp".
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some(EvidenceKind::Mp4);
    }
    // Matroska/EBML header with the "webm" document type near the start.
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
        && bytes
            .get(..64.min(bytes.len()))
            .is_some_and(|head| head.windows(4).any(|w| w == b"webm"))
    {
        return Some(EvidenceKind::Webm);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(EvidenceKind::Zip);
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let printable = text
        .chars()
        .all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r' | '\x0c' | '\x1b'));
    if text.is_empty() || !printable {
        return None;
    }
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    {
        return Some(EvidenceKind::Json);
    }
    Some(EvidenceKind::Text)
}

/// Longest stored file name, in characters.
pub const FILENAME_MAX: usize = 120;

/// A file name safe to store and to send back in `Content-Disposition`: the
/// last path segment only, without control characters or characters that
/// are special in headers or on common filesystems, trimmed and shortened
/// (keeping the extension). An empty result becomes `evidence.{ext}`.
#[must_use]
pub fn sanitize_filename(raw: &str, kind: EvidenceKind) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '"' | '\'' | ':' | '*' | '?' | '<' | '>' | '|' | ';') {
                '_'
            } else if c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned
        .split(' ')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c == ' ' || c == '_');
    if trimmed.is_empty() {
        return format!("evidence.{}", kind.extension());
    }
    if trimmed.chars().count() <= FILENAME_MAX {
        return trimmed.to_owned();
    }
    // Keep a short extension when shortening.
    let (stem, extension) = match trimmed.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.chars().count() <= 10 => (stem, Some(ext)),
        _ => (trimmed, None),
    };
    let room = FILENAME_MAX - extension.map_or(0, |ext| ext.chars().count() + 1);
    let stem: String = stem.chars().take(room).collect();
    match extension {
        Some(ext) => format!("{}.{ext}", stem.trim_end()),
        None => stem.trim_end().to_owned(),
    }
}

/// An ASCII stand-in for the `filename=` parameter; the exact name goes in
/// `filename*=` (RFC 6266), which every current browser reads.
#[must_use]
pub fn ascii_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// `filename*` value: UTF-8, percent-encoded (RFC 5987).
#[must_use]
pub fn encoded_filename(name: &str) -> String {
    let mut out = String::from("UTF-8''");
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn binary_formats_are_recognised_by_signature() {
        assert_eq!(sniff(PNG), Some(EvidenceKind::Png));
        assert_eq!(
            sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]),
            Some(EvidenceKind::Jpeg)
        );
        assert_eq!(sniff(b"GIF89a\x01\0\x01\0"), Some(EvidenceKind::Gif));
        assert_eq!(sniff(b"RIFF\x10\0\0\0WEBPVP8 "), Some(EvidenceKind::Webp));
        assert_eq!(sniff(b"%PDF-1.7\n%..."), Some(EvidenceKind::Pdf));
        assert_eq!(
            sniff(b"\0\0\0\x18ftypmp42\0\0\0\0"),
            Some(EvidenceKind::Mp4)
        );
        assert_eq!(
            sniff(b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\x82\x84webm"),
            Some(EvidenceKind::Webm)
        );
        assert_eq!(sniff(b"PK\x03\x04\x14\0"), Some(EvidenceKind::Zip));
    }

    #[test]
    fn text_and_json_are_recognised_by_content() {
        assert_eq!(
            sniff(b"2026-12-01 ERROR payment declined\n\x1b[31mred\x1b[0m\n"),
            Some(EvidenceKind::Text)
        );
        assert_eq!(sniff(b"  {\"status\": 500}"), Some(EvidenceKind::Json));
        assert_eq!(sniff(b"[1, 2"), Some(EvidenceKind::Text));
        assert_eq!(sniff("caf\u{e9}".as_bytes()), Some(EvidenceKind::Text));
    }

    #[test]
    fn disguised_and_unknown_files_are_refused() {
        // A Windows executable, whatever it is called.
        assert_eq!(sniff(b"MZ\x90\0\x03\0\0\0\x04\0"), None);
        // An ELF binary, and a file with NUL bytes.
        assert_eq!(sniff(b"\x7fELF\x02\x01\x01"), None);
        assert_eq!(sniff(b"hello\0world"), None);
        // Not UTF-8.
        assert_eq!(sniff(&[0xC3, 0x28, 0x41]), None);
        assert_eq!(sniff(b""), None);
        // A truncated PNG signature is not a PNG.
        assert_eq!(sniff(b"\x89PNG"), None);
    }

    #[test]
    fn only_images_are_inline() {
        assert!(EvidenceKind::Png.is_image());
        assert!(!EvidenceKind::Pdf.is_image());
        assert!(!EvidenceKind::Text.is_image());
        assert_eq!(
            EvidenceKind::from_content_type("image/webp"),
            Some(EvidenceKind::Webp)
        );
    }

    #[test]
    fn file_names_lose_paths_and_header_breaking_characters() {
        assert_eq!(
            sanitize_filename(
                "C:\\Users\\ana\\Desktop\\checkout error.png",
                EvidenceKind::Png
            ),
            "checkout error.png"
        );
        assert_eq!(
            sanitize_filename("../../etc/passwd", EvidenceKind::Text),
            "passwd"
        );
        assert_eq!(
            sanitize_filename("a\"b;c\r\nd.log", EvidenceKind::Text),
            "a_b_c__d.log"
        );
        assert_eq!(sanitize_filename("...", EvidenceKind::Png), "evidence.png");
        assert_eq!(sanitize_filename("", EvidenceKind::Pdf), "evidence.pdf");
        assert_eq!(
            sanitize_filename("tela   inicial.png", EvidenceKind::Png),
            "tela inicial.png"
        );
    }

    #[test]
    fn long_names_are_cut_keeping_the_extension() {
        let long = format!("{}.png", "x".repeat(300));
        let name = sanitize_filename(&long, EvidenceKind::Png);
        assert_eq!(name.chars().count(), FILENAME_MAX);
        assert!(name.ends_with(".png"));
    }

    #[test]
    fn header_forms_of_the_name() {
        assert_eq!(ascii_filename("relatório.pdf"), "relat_rio.pdf");
        assert_eq!(
            encoded_filename("relatório 1.pdf"),
            "UTF-8''relat%C3%B3rio%201.pdf"
        );
    }
}
