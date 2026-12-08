//! Vault attachments, read side (ADR-026 § 3, 5; PRD-046 A1a): images and PDFs the index
//! records during its walk, listed at `GET /api/attachments` and served at
//! `GET|HEAD /api/attachments/{*path}`, both on the UI vault (`?vault=`) with the `read` role.
//!
//! A served file must have an allowed extension **and** first bytes of that type (`sniff`);
//! `Content-Type` is the sniffed type and the headers never let a browser run it as a page.

use axum::body::{Body, Bytes};
use axum::extract::Path as UrlPath;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio_stream::StreamExt;
use tokio_util::io::ReaderStream;

use crate::api::Ui;
use crate::server::{ApiError, Shared};

/// The allowed types (owner M5) by extension, matched without case.
const TYPES: [(&str, &str); 8] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("svg", "image/svg+xml"),
    ("pdf", "application/pdf"),
];

/// `GET /api/attachments` answers at most this many (`truncated` says when more exist).
const MAX_LISTED: usize = 20_000;

/// The bytes read from the file before answering, enough for an SVG's prolog.
const SNIFF_BYTES: usize = 8192;

/// Every type but PDF: `sandbox` blocks scripts even when an SVG is opened as a page.
const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox";
/// No `sandbox`: the browsers' PDF viewers refuse a sandboxed document (ADR-026 § 5).
const CSP_PDF: &str = "default-src 'none'; frame-ancestors 'self'";

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/attachments", get(list))
        .route("/api/attachments/{*path}", get(serve))
}

/// The headers this binary sets on every attachment it answers, its own or a remote vault's
/// (ADR-026 § 5, 8): never sniffed, never run as a page (`sandbox` but for a PDF), never
/// embedded by another site, revalidated before reuse.
pub(crate) fn safe_headers(mime: &str) -> [(HeaderName, &'static str); 4] {
    let csp = if mime == "application/pdf" {
        CSP_PDF
    } else {
        CSP
    };
    [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, csp),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
        (header::CACHE_CONTROL, "private, no-cache"),
    ]
}

/// The type an allowed extension promises, `None` for any other file name.
pub(crate) fn type_of_name(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    TYPES
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map(|(_, mime)| *mime)
}

/// A vault-relative path the index records as an attachment: an allowed extension and no
/// segment starting with `.` (`.git`, `.obsidian`, hidden and temp files).
pub(crate) fn is_attachment(rel: &str) -> bool {
    !rel.split('/').any(|segment| segment.starts_with('.')) && type_of_name(rel).is_some()
}

/// The type the first bytes of a file show, or `None` when they match no allowed type.
pub(crate) fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else if is_avif(head) {
        Some("image/avif")
    } else if head.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if utf8_prefix(head).and_then(svg_root).is_some() {
        Some("image/svg+xml")
    } else {
        None
    }
}

/// An ISO-BMFF `ftyp` box whose major or a compatible brand is `avif` or `avis`.
fn is_avif(head: &[u8]) -> bool {
    if head.len() < 16 || &head[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let compatible = head.get(16..size.min(head.len())).unwrap_or_default();
    std::iter::once(&head[8..12])
        .chain(compatible.as_chunks::<4>().0.iter().map(|brand| &brand[..]))
        .any(|brand| brand == b"avif" || brand == b"avis")
}

/// The text of `head`, ignoring a character cut by the end of the buffer.
fn utf8_prefix(head: &[u8]) -> Option<&str> {
    match std::str::from_utf8(head) {
        Ok(text) => Some(text),
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&head[..e.valid_up_to()]).ok(),
        Err(_) => None,
    }
}

fn skip_ws(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\r', '\n'])
}

/// The text after the first `>` outside quotes, with what came before it; `None` when the
/// tag does not end in `text` or `stop` appears outside quotes first.
fn tag_end(text: &str, stop: Option<char>) -> Option<(&str, &str)> {
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some((&text[..i], &text[i + 1..])),
            (None, c) if Some(c) == stop => return None,
            _ => {}
        }
    }
    None
}

/// An SVG document: optional BOM and whitespace, an optional XML declaration, comments and
/// `<!DOCTYPE svg …>`, then an `svg` root element without an XHTML namespace.
///
/// Fails closed: another processing instruction (`<?xml-stylesheet` could turn the file into
/// HTML), a DOCTYPE internal subset or a `&` on the root (an entity or character reference
/// could spell the XHTML namespace) is refused.
fn svg_root(text: &str) -> Option<()> {
    let mut rest = skip_ws(text.strip_prefix('\u{feff}').unwrap_or(text));
    if let Some(after) = rest.strip_prefix("<?xml") {
        if !after.starts_with([' ', '\t', '\r', '\n']) {
            return None;
        }
        rest = after.split_once("?>")?.1;
    }
    loop {
        rest = skip_ws(rest);
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.split_once("-->")?.1;
        } else if let Some(after) = rest.strip_prefix("<!DOCTYPE") {
            let name = skip_ws(after);
            if name.len() == after.len() {
                return None;
            }
            let after = name.strip_prefix("svg")?;
            if !after.starts_with([' ', '\t', '\r', '\n', '>']) {
                return None;
            }
            rest = tag_end(after, Some('['))?.1;
        } else {
            let after = rest.strip_prefix("<svg")?;
            if !after.starts_with([' ', '\t', '\r', '\n', '>', '/']) {
                return None;
            }
            let (attributes, _) = tag_end(after, None)?;
            let xhtml = attributes.contains("http://www.w3.org/1999/xhtml");
            return (!xhtml && !attributes.contains('&')).then_some(());
        }
    }
}

/// `inline` with the file name twice: an ASCII fallback and the UTF-8 original (RFC 6266).
fn disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| match c {
            ' ' => ' ',
            '"' | '\\' => '_',
            c if c.is_ascii_graphic() => c,
            _ => '_',
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("inline; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

fn etag_matches(if_none_match: Option<&HeaderValue>, etag: &str) -> bool {
    if_none_match
        .and_then(|v| v.to_str().ok())
        .is_some_and(|tags| {
            tags.split(',')
                .map(str::trim)
                .any(|tag| tag == "*" || tag.trim_start_matches("W/") == etag)
        })
}

/// `{ attachments: [{ path, size }], truncated }`, sorted by path, from the index.
async fn list(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    Ok(Json(listing(vault.attachments().await?, MAX_LISTED)))
}

fn listing(all: Vec<(String, u64)>, max: usize) -> Value {
    let truncated = all.len() > max;
    let attachments: Vec<Value> = all
        .into_iter()
        .take(max)
        .map(|(path, size)| json!({ "path": path, "size": size }))
        .collect();
    json!({ "attachments": attachments, "truncated": truncated })
}

/// One attachment, sniffed and streamed from the handle `Vault::open_attachment` opened.
/// `HEAD` is the same answer without its body (axum's `get`).
async fn serve(
    Ui(_, vault): Ui,
    UrlPath(path): UrlPath<String>,
    request: HeaderMap,
) -> Result<Response, ApiError> {
    let (file, meta) = vault.open_attachment(&path).await?;
    let name = path.rsplit('/').next().unwrap_or(&path);
    let promised = type_of_name(name).ok_or_else(|| ApiError::not_found("Attachment not found"))?;
    let mut file = tokio::fs::File::from_std(file);
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    (&mut file)
        .take(SNIFF_BYTES as u64)
        .read_to_end(&mut head)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if sniff(&head) != Some(promised) {
        return Err(ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "The file's content does not match its extension".into(),
        ));
    }
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let etag = format!("\"{size:x}-{mtime:x}\"");
    let headers = [
        (header::CONTENT_TYPE, promised.to_string()),
        (header::CONTENT_DISPOSITION, disposition(name)),
        (header::ETAG, etag.clone()),
    ];
    let safe = safe_headers(promised);
    if etag_matches(request.get(header::IF_NONE_MATCH), &etag) {
        return Ok((StatusCode::NOT_MODIFIED, headers, safe).into_response());
    }
    // The rest of the same handle, bounded by the size it had when opened.
    let rest = ReaderStream::new(file.take(size.saturating_sub(head.len() as u64)));
    let body = tokio_stream::once(Ok::<_, std::io::Error>(Bytes::from(head))).chain(rest);
    Ok((
        headers,
        safe,
        [(header::CONTENT_LENGTH, size.to_string())],
        Body::from_stream(body),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn extensions_and_hidden_paths() {
        assert_eq!(type_of_name("a/Photo.JPG"), Some("image/jpeg"));
        assert_eq!(type_of_name("x.svgz"), None);
        assert_eq!(type_of_name("png"), None);
        assert!(is_attachment("attachments/x.pdf"));
        for hidden in [
            ".git/x.png",
            "a/.hidden.png",
            ".obsidian/x.png",
            "x.md",
            "x.html",
        ] {
            assert!(!is_attachment(hidden), "{hidden}");
        }
    }

    #[test]
    fn binary_types_by_magic_bytes() {
        assert_eq!(sniff(PNG), Some("image/png"));
        assert_eq!(sniff(b"\xFF\xD8\xFF\xE0\0\x10JFIF"), Some("image/jpeg"));
        assert_eq!(sniff(b"GIF89a\x01\0"), Some("image/gif"));
        assert_eq!(sniff(b"GIF87a"), Some("image/gif"));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), None);
        assert_eq!(sniff(b"%PDF-1.7\n"), Some("application/pdf"));
        assert_eq!(
            sniff(b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf"),
            Some("image/avif")
        );
        assert_eq!(
            sniff(b"\0\0\0\x1cftypavis\0\0\0\0avismsf1miaf"),
            Some("image/avif")
        );
        // A compatible brand inside the box counts, one after it does not.
        assert_eq!(
            sniff(b"\0\0\0\x18ftypmif1\0\0\0\0mif1avif"),
            Some("image/avif")
        );
        assert_eq!(sniff(b"\0\0\0\x14ftypmif1\0\0\0\0mif1avif"), None);
        assert_eq!(sniff(b"\0\0\0\x18ftypisom\0\0\0\0isomiso2"), None);
        for other in [
            &b""[..],
            b"<html>",
            b"MZ\x90\0",
            b"PK\x03\x04",
            b" %PDF-1.7",
        ] {
            assert_eq!(sniff(other), None, "{other:?}");
        }
    }

    #[test]
    fn svg_prologs_are_accepted() {
        for svg in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            "\u{feff}<svg>",
            " \n\t<svg\nviewBox=\"0 0 1 1\">",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\">",
            "<!-- made by hand --><svg>",
            "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n<svg>",
            "<?xml version=\"1.0\"?><!-- a --><!DOCTYPE svg><!-- b --><svg width=\"a>b\"><script>alert(1)</script></svg>",
        ] {
            assert_eq!(sniff(svg.as_bytes()), Some("image/svg+xml"), "{svg}");
        }
        // A multi-byte character cut by the end of the buffer.
        assert_eq!(sniff(&"<svg>é".as_bytes()[..6]), Some("image/svg+xml"));
    }

    #[test]
    fn svg_lookalikes_are_refused() {
        for not_svg in [
            "<html><svg>",
            "<!DOCTYPE html><svg>",
            "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><svg/></html>",
            "<svg xmlns=\"http://www.w3.org/1999/xhtml\">",
            "<svg xmlns:h='http://www.w3.org/1999/xhtml'>",
            "<svg width=\"a>b\" xmlns=\"http://www.w3.org/1999/xhtml\">",
            "<svg xmlns=\"http://www.w3.org/1999/&#x78;html\">",
            "<svg:svg xmlns:svg=\"http://www.w3.org/2000/svg\">",
            "<svgfoo>",
            "<SVG>",
            "<svg",
            "<!-- never closed <svg>",
            "<?xml-stylesheet type=\"text/xsl\" href=\"x.xsl\"?><svg>",
            "<?xml version=\"1.0\"?><?xml-stylesheet href=\"x\"?><svg>",
            "<!DOCTYPE svg [<!ENTITY x \"y\">]><svg>",
            "<!DOCTYPEsvg><svg>",
            "<!DOCTYPE svgx><svg>",
            "text <svg>",
        ] {
            assert_eq!(sniff(not_svg.as_bytes()), None, "{not_svg}");
        }
        assert_eq!(sniff(b"<svg>\xff\xfe"), None, "not UTF-8");
    }

    #[test]
    fn content_disposition_keeps_the_name_safe() {
        assert_eq!(
            disposition("photo.png"),
            "inline; filename=\"photo.png\"; filename*=UTF-8''photo.png"
        );
        assert_eq!(
            disposition("été \"x\".pdf"),
            "inline; filename=\"_t_ _x_.pdf\"; filename*=UTF-8''%C3%A9t%C3%A9%20%22x%22.pdf"
        );
        assert!(HeaderValue::from_str(&disposition("a\r\nb\u{202e}.png")).is_ok());
    }

    #[test]
    fn the_list_is_cut_and_says_so() {
        let all = |n: u64| (0..n).map(|i| (format!("{i}.png"), i)).collect::<Vec<_>>();
        assert_eq!(
            listing(all(2), 2),
            json!({ "attachments": [{ "path": "0.png", "size": 0 }, { "path": "1.png", "size": 1 }], "truncated": false })
        );
        let cut = listing(all(3), 2);
        assert_eq!(cut["truncated"], true);
        assert_eq!(cut["attachments"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn if_none_match_lists() {
        let tag = "\"1-2\"";
        let header = |v: &'static str| Some(HeaderValue::from_static(v));
        assert!(etag_matches(header("\"1-2\"").as_ref(), tag));
        assert!(etag_matches(header("\"0\", W/\"1-2\"").as_ref(), tag));
        assert!(etag_matches(header("*").as_ref(), tag));
        assert!(!etag_matches(header("\"1-3\"").as_ref(), tag));
        assert!(!etag_matches(None, tag));
    }
}
