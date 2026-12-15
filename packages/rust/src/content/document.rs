//! A rich text document: ProseMirror's JSON, held to the contract's closed schema. This is where
//! stored cross-site scripting would get in, so whatever is not listed here is refused.

use serde_json::{Map, Value};

use super::unique_json;

const ROOT: [&str; 1] = ["doc"];
const BLOCKS: [&str; 7] = [
    "paragraph",
    "heading",
    "blockquote",
    "code_block",
    "bullet_list",
    "ordered_list",
    "horizontal_rule",
];
const INLINE: [&str; 2] = ["text", "hard_break"];
const LINK_SCHEMES: [&str; 4] = ["http:", "https:", "mailto:", "tel:"];

/// The document as written, member order included, or why it is not one.
///
/// Its depth is bounded by [`unique_json::DEEPEST_DOCUMENT`], which bounds every walk of it here; one
/// stored is read to [`unique_json::DEEPEST_STORED`].
pub fn read(written: &str) -> Result<Value, String> {
    let mut document = parse(written)?;

    check_node(&mut document, &ROOT, false)?;

    Ok(document)
}

/// Whether a stored value is a document, which a read answers as stored: an object whose `type` is
/// `"doc"` and whose `content` is a list. Anything else, which no write stores, reads as null.
pub fn is_stored(value: &Value) -> bool {
    value["type"] == "doc" && value["content"].is_array()
}

/// A document, or a part of one, as written and not yet held to the schema.
pub(super) fn parse(written: &str) -> Result<Value, String> {
    // A parsed number no longer tells 2.0 from 2, and a document's numbers are all whole.
    if has_point_or_exponent(written) {
        return Err("a number in a document is a whole number, without point or exponent".to_owned());
    }

    unique_json::parse_document(written)
        .map_err(|_| "the document names a member twice, nests too deep or holds a number out of range".to_owned())
}

/// Holds one block node of the schema, a paragraph or a list among them, to it.
pub(super) fn check_block_node(node: &mut Value) -> Result<(), String> {
    check_node(node, &BLOCKS, false)
}

/// What a node of this type holds in `content`, and the fewest it holds.
fn content_of(kind: &str) -> (&'static [&'static str], usize) {
    match kind {
        "doc" | "blockquote" | "list_item" => (&BLOCKS, 1),
        "paragraph" | "heading" => (&INLINE, 0),
        "code_block" => (&["text"], 0),
        "bullet_list" | "ordered_list" => (&["list_item"], 1),
        _ => (&[], 0),
    }
}

fn check_node(node: &mut Value, allowed: &[&str], takes_marks: bool) -> Result<(), String> {
    let Value::Object(members) = node else {
        return Err("a node is an object".to_owned());
    };
    let kind = members
        .get("type")
        .and_then(Value::as_str)
        .and_then(|kind| allowed.iter().find(|allowed| **allowed == kind))
        .copied()
        .ok_or_else(|| format!("a node here has one of these types: {}", allowed.join(", ")))?;
    let (children, fewest) = content_of(kind);
    let mut child_count = 0;
    let mut has_text = false;

    for (name, member) in members.iter_mut() {
        match (name.as_str(), member) {
            ("type", _) => {}
            ("attrs", Value::Object(attributes)) => check_attributes(kind, attributes)?,
            ("content", Value::Array(nodes)) => {
                for (position, child) in nodes.iter_mut().enumerate() {
                    let allowed: &[&str] = if kind == "list_item" && position == 0 {
                        &["paragraph"]
                    } else {
                        children
                    };

                    check_node(child, allowed, matches!(kind, "paragraph" | "heading"))?;
                }
                child_count = nodes.len();
            }
            ("marks", Value::Array(marks)) if takes_marks || marks.is_empty() => check_marks(marks)?,
            ("text", Value::String(text)) if kind == "text" && !text.is_empty() => has_text = true,
            _ => return Err(format!("a `{kind}` node does not take this member or value")),
        }
    }

    if child_count < fewest {
        return Err(format!("a `{kind}` node holds something"));
    }

    if kind == "text" && !has_text {
        return Err("a text node has a text".to_owned());
    }

    Ok(())
}

fn check_attributes(kind: &str, attributes: &mut Map<String, Value>) -> Result<(), String> {
    for (name, value) in attributes {
        match (kind, name.as_str()) {
            ("heading", "level") if matches!(value.as_i64(), Some(1..=6)) => {}
            // `-0` is read as a double; it is the whole number 0.
            ("ordered_list", "order") if value.as_f64() == Some(0.0) => *value = 0.into(),
            ("ordered_list", "order") if value.is_i64() => {}
            _ => return Err(format!("a `{kind}` node does not take this attribute or value")),
        }
    }

    Ok(())
}

fn check_marks(marks: &[Value]) -> Result<(), String> {
    let mut kinds = Vec::new();

    for mark in marks {
        let kind = check_mark(mark)?;

        if kinds.contains(&kind) {
            return Err(format!("a node holds the `{kind}` mark once"));
        }

        kinds.push(kind);
    }

    Ok(())
}

/// The mark's type, once the mark is one the schema takes.
fn check_mark(mark: &Value) -> Result<&str, String> {
    let refused = || "a mark is `link` with an href that is taken, `em`, `strong` or `code`".to_owned();
    let members = mark.as_object().ok_or_else(refused)?;
    let kind = members.get("type").and_then(Value::as_str).ok_or_else(refused)?;
    let mut has_href = false;

    for (name, member) in members {
        match (name.as_str(), member) {
            ("type", _) => {}
            ("attrs", Value::Object(attributes)) => {
                for (name, value) in attributes {
                    match (kind, name.as_str(), value) {
                        ("link", "href", Value::String(href)) if is_linkable(href) => has_href = true,
                        _ => return Err(refused()),
                    }
                }
            }
            _ => return Err(refused()),
        }
    }

    match kind {
        "link" if has_href => Ok(kind),
        "em" | "strong" | "code" => Ok(kind),
        _ => Err(refused()),
    }
}

/// The contract's rule, on the href exactly as written: nothing stripped or decoded. A scheme is
/// one of the four taken, or there is no text any reader could take for one.
fn is_linkable(href: &str) -> bool {
    if href.is_empty() || href.bytes().any(|byte| byte.is_ascii_control()) {
        return false;
    }

    let has_taken_scheme = LINK_SCHEMES.iter().any(|scheme| {
        href.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    });
    let before_path = href.split(['/', '?', '#']).next().unwrap_or_default();

    has_taken_scheme || !before_path.contains([':', '&'])
}

/// Whether any number of a well-formed JSON text is written with a point or an exponent.
fn has_point_or_exponent(json: &str) -> bool {
    let mut is_in_string = false;
    let mut is_escaped = false;
    let mut previous = 0;

    json.bytes().any(|byte| {
        let is_after_digit = u8::is_ascii_digit(&previous);
        previous = byte;

        if is_in_string {
            is_in_string = is_escaped || byte != b'"';
            is_escaped = !is_escaped && byte == b'\\';

            return false;
        }

        is_in_string = byte == b'"';

        byte == b'.' || (matches!(byte, b'e' | b'E') && is_after_digit)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn paragraph(content: &str) -> String {
        format!(r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{content}]}}]}}"#)
    }

    fn ordered(order: &str) -> String {
        format!(
            r#"{{"type":"doc","content":[{{"type":"ordered_list","attrs":{{"order":{order}}},"content":[{{"type":"list_item","content":[{{"type":"paragraph"}}]}}]}}]}}"#
        )
    }

    #[test]
    fn a_document_is_kept_as_written_with_its_members_in_their_order() {
        let written = r#"{"content":[{"content":[{"marks":[{"type":"em"},{"attrs":{"href":"/x"},"type":"link"}],"text":" a\u0000 2.0 \"e1 ","type":"text"}],"type":"paragraph"}],"type":"doc"}"#;

        assert_eq!(read(written).expect("a document").to_string(), written);
    }

    #[test]
    fn a_duplicate_member_is_refused_at_any_depth() {
        for content in [
            r#"{"type":"text","text":"a","text":"b"}"#,
            r#"{"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"javascript:x","href":"/a"}}]}"#,
            r#"{"type":"text","text":"a","marks":[{"type":"link","attrs":{"href":"/a","href":"javascript:x"}}]}"#,
        ] {
            assert!(read(&paragraph(content)).is_err(), "{content}");
        }
    }

    #[test]
    fn an_order_is_a_whole_number_of_64_bits_as_written() {
        for (written, order) in [
            ("-0", 0),
            ("9223372036854775807", i64::MAX),
            ("-9223372036854775808", i64::MIN),
        ] {
            let document = read(&ordered(written)).expect(written);

            assert_eq!(document["content"][0]["attrs"]["order"], json!(order));
        }
        for written in [
            "1.0",
            "2e0",
            "2E+1",
            "-0.0",
            "9223372036854775808",
            "-9223372036854775809",
            "1e400",
            r#""1""#,
        ] {
            assert!(read(&ordered(written)).is_err(), "{written}");
        }
    }

    #[test]
    fn a_href_has_a_scheme_taken_or_none_at_all() {
        for href in [
            "https:javascript:x",
            "HtTp://a",
            "mailto:a b",
            "tel:+1",
            "#a:b",
            "?a&b",
            "//host",
            " ",
            "é",
        ] {
            assert!(is_linkable(href), "{href:?}");
        }
        for href in [
            "",
            "javascript:x",
            " https://a",
            "httpſ://a",
            "a&b",
            "&#106;avascript:x",
            "/a\n",
            "/a\u{7f}",
            "htt",
        ] {
            assert_eq!(is_linkable(href), href == "htt", "{href:?}");
        }
    }

    #[test]
    fn a_document_nests_252_quotes_and_however_deep_is_only_refused() {
        let quoted = |levels: usize| {
            format!(
                r#"{{"type":"doc","content":[{}{{"type":"paragraph","content":[{{"type":"text","text":"x"}}]}}{}]}}"#,
                r#"{"type":"blockquote","content":["#.repeat(levels),
                "]}".repeat(levels)
            )
        };

        assert!(read(&quoted(252)).is_ok());
        // The deepest that fits, and one more.
        assert!(read(&quoted(1021)).is_ok());
        assert!(read(&quoted(1022)).is_err());
        assert!(read(&quoted(100_000)).is_err());
    }
}
