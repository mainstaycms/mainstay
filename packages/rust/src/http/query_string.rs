//! Reads `where` and `uri` off the raw query string. The framework's query parser turns bytes that
//! are not UTF-8 into U+FFFD and drops a name nested too deep, which would list everything
//! unfiltered.

use crate::content::refusal::Refusal;
use crate::http::middleware::valid_path_encoding::percent_decoded;

/// The one `where` of a query, decoded. Any other shape of it is refused, never passed over.
pub fn where_parameter(query: Option<&str>) -> Result<Option<String>, Refusal> {
    let mut found = None;

    for pair in query.unwrap_or_default().split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let name = form_decoded(name);

        if name.starts_with(b"where[") || (name == b"where" && found.is_some()) {
            return Err(Refusal::unprocessable("where must be given once, as one JSON object"));
        }

        if name == b"where" {
            let value = String::from_utf8(form_decoded(value))
                .map_err(|_| Refusal::unprocessable("where is not valid UTF-8"))?;
            found = Some(value);
        }
    }

    Ok(found)
}

/// The `uri` of a query, decoded: the last one given. `None` for none, a list, or bytes that are
/// not UTF-8, none of which any path is.
pub fn uri_parameter(query: Option<&str>) -> Option<String> {
    let value = query
        .unwrap_or_default()
        .split('&')
        .map(|pair| pair.split_once('=').unwrap_or((pair, "")))
        .map(|(name, value)| (form_decoded(name), value))
        .rfind(|(name, _)| name == b"uri" || name.starts_with(b"uri["))
        .filter(|(name, _)| name == b"uri")?
        .1;

    String::from_utf8(form_decoded(value)).ok()
}

/// `application/x-www-form-urlencoded`: a `+` is a space.
fn form_decoded(text: &str) -> Vec<u8> {
    percent_decoded(&text.replace('+', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_decoded() {
        assert_eq!(where_parameter(None), Ok(None));
        assert_eq!(where_parameter(Some("sort=id&Where=1&wherever=1")), Ok(None));
        assert_eq!(
            where_parameter(Some("wh%65re=%7B+%22%EF%BF%BD%2B%22%7D&page=1")),
            Ok(Some("{ \"\u{fffd}+\"}".to_owned()))
        );
        assert_eq!(where_parameter(Some("where")), Ok(Some(String::new())));
    }

    #[test]
    fn a_uri_is_the_last_given_and_no_list() {
        assert_eq!(uri_parameter(Some("uri=%2Fa&uri=/b+c")), Some("/b c".to_owned()));
        for query in ["", "uri[]=/a", "uri=/a&uri[0]=/b", "uri=%ff"] {
            assert_eq!(uri_parameter(Some(query)), None, "{query}");
        }
    }

    #[test]
    fn any_other_shape_is_refused() {
        let nested = format!("where{}=1", "[a]".repeat(100));

        for query in [
            "where[views]=0",
            "where[]=",
            "where%5Bviews%5D=0",
            "where[=1",
            nested.as_str(),
            "where=%7B%7D&where=%7B%7D",
            "where=&where=%7B%7D",
            "where=%FF",
            "where=%C3",
        ] {
            assert!(where_parameter(Some(query)).is_err(), "{query}");
        }
    }
}
