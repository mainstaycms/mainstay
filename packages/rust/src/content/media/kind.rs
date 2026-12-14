//! What the library holds: an image, judged by its bytes, or a document of one of these kinds,
//! judged by its extension and its bytes together. Nothing a browser would run is either.

use image::ImageFormat;

const ZIP: &[u8] = b"PK\x03\x04";
/// A zip holding nothing is its end record alone.
const EMPTY_ZIP: &[u8] = b"PK\x05\x06";
/// The compound file Office wrote before its XML formats.
const OLE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
const PDF: &[u8] = b"%PDF-";
/// How far from the end of an Office file its central directory, which names every entry, is
/// looked for.
const DIRECTORY_BYTES: usize = 512 * 1024;

/// How a file's bytes show it to be of a kind.
#[derive(Clone, Copy)]
enum Proof {
    /// What its files begin with.
    Signature(&'static [u8]),
    /// A zip, empty or not.
    Zip,
    /// A zip whose directory names the folder only this Office kind has.
    Office(&'static str),
    /// A zip whose first entry, stored, says the kind's own media type.
    OpenDocument,
    Text,
}

pub struct DocumentKind {
    pub extension: &'static str,
    pub media_type: &'static str,
    proof: Proof,
}

const fn kind(extension: &'static str, media_type: &'static str, proof: Proof) -> DocumentKind {
    DocumentKind {
        extension,
        media_type,
        proof,
    }
}

pub const DOCUMENT_KINDS: [DocumentKind; 13] = [
    kind("pdf", "application/pdf", Proof::Signature(PDF)),
    kind("doc", "application/msword", Proof::Signature(OLE)),
    kind(
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Proof::Office("word/"),
    ),
    kind("xls", "application/vnd.ms-excel", Proof::Signature(OLE)),
    kind(
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Proof::Office("xl/"),
    ),
    kind("ppt", "application/vnd.ms-powerpoint", Proof::Signature(OLE)),
    kind(
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Proof::Office("ppt/"),
    ),
    kind("odt", "application/vnd.oasis.opendocument.text", Proof::OpenDocument),
    kind(
        "ods",
        "application/vnd.oasis.opendocument.spreadsheet",
        Proof::OpenDocument,
    ),
    kind(
        "odp",
        "application/vnd.oasis.opendocument.presentation",
        Proof::OpenDocument,
    ),
    kind("txt", "text/plain", Proof::Text),
    kind("csv", "text/csv", Proof::Text),
    kind("zip", "application/zip", Proof::Zip),
];

/// The media type of an image's original, `None` where the bytes are no image the library takes.
pub fn image_media_type(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        format @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP) => {
            Some(format.to_mime_type())
        }
        _ => None,
    }
}

/// The kind of a document of this name and these bytes.
pub fn document_kind(name: &str, bytes: &[u8]) -> Option<&'static DocumentKind> {
    let (_, extension) = name.rsplit_once('.')?;
    let kind = DOCUMENT_KINDS
        .iter()
        .find(|kind| kind.extension.eq_ignore_ascii_case(extension))?;
    let is_of_its_kind = match kind.proof {
        Proof::Signature(signature) => bytes.starts_with(signature),
        Proof::Zip => bytes.starts_with(ZIP) || bytes.starts_with(EMPTY_ZIP),
        Proof::Office(folder) => {
            let directory = &bytes[bytes.len().saturating_sub(DIRECTORY_BYTES)..];

            bytes.starts_with(ZIP) && holds(directory, "[Content_Types].xml") && holds(directory, folder)
        }
        Proof::OpenDocument => is_open_document(bytes, kind.media_type),
        Proof::Text => is_text(bytes),
    };

    is_of_its_kind.then_some(kind)
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|window| window == text.as_bytes())
}

/// The first entry's name begins at byte 30, its stored content right after, then the next entry:
/// a longer type, such as a template's, is another kind.
fn is_open_document(bytes: &[u8], media_type: &str) -> bool {
    bytes.starts_with(ZIP)
        && bytes
            .get(30..)
            .and_then(|entry| entry.strip_prefix(b"mimetype"))
            .and_then(|content| content.strip_prefix(media_type.as_bytes()))
            .is_some_and(|next| next.starts_with(b"PK"))
}

/// Two bytes or more, none a control byte no text holds, and no markup at the start.
fn is_text(bytes: &[u8]) -> bool {
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);

    bytes.len() > 1
        && !bytes
            .iter()
            .any(|byte| matches!(byte, 0x00..=0x06 | 0x0e..=0x1a | 0x1c..=0x1f))
        && !body.trim_ascii_start().starts_with(b"<")
}

/// The kind a stored media type is of, none for an image's.
pub fn document_of_type(media_type: &str) -> Option<&'static DocumentKind> {
    DOCUMENT_KINDS.iter().find(|kind| kind.media_type == media_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_its_extension_and_its_bytes_together() {
        let extension = |name, bytes: &[u8]| document_kind(name, bytes).map(|kind| kind.extension);

        let office = b"PK\x03\x04....[Content_Types].xml....word/document.xml";
        let open = b"PK\x03\x04..........................mimetypeapplication/vnd.oasis.opendocument.textPK";
        let template =
            b"PK\x03\x04..........................mimetypeapplication/vnd.oasis.opendocument.text-templatePK";

        for (name, bytes) in [
            ("a.PDF", &b"%PDF-1.7"[..]),
            ("a.doc", OLE),
            ("a.docx", office),
            ("a.odt", open),
            ("a.zip", b"PK\x03\x04junk"),
            ("a.zip", b"PK\x05\x06"),
            ("a.csv", b"a,b\n"),
            ("a.txt", b"caf\xe9\n"),
            ("a.txt", b"\x93quoted\x94\r\n"),
            ("a.txt", b"\x1b[1ma\t\x0c\x07"),
            ("a.txt", b"{\"a\":1}"),
        ] {
            assert!(extension(name, bytes).is_some(), "{name} {bytes:?}");
        }
        for (name, bytes) in [
            ("a.pdf", &b"text"[..]),
            ("a.html", b"<html>"),
            ("a.docx", b"PK\x03\x04junk"),
            ("a.xlsx", office),
            ("a.ods", open),
            ("a.odt", template),
            ("a.txt", b""),
            ("a.txt", b"a"),
            ("a.txt", b" <script>"),
            ("a.txt", b"\xef\xbb\xbf\n<svg/>"),
            ("a.txt", b"a\0"),
            ("a.txt", b"a\x01"),
            ("a.csv", b"a\x1a"),
            ("a.txt", b"\xff\xfea\0"),
            ("pdf", b"%PDF-"),
        ] {
            assert_eq!(extension(name, bytes).map(|_| name), None, "{bytes:?}");
        }
    }
}
