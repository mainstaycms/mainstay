use super::refusal::Refusal;

/// The content locale a request reads, the first configured when it names none. What comes back
/// is the configured spelling, so a client's own string never reaches a query.
pub fn requested_locale<'a>(requested: Option<&str>, configured: &'a [String]) -> Result<&'a str, Refusal> {
    let locale = match requested {
        Some(requested) => configured.iter().find(|locale| *locale == requested),
        None => configured.first(),
    };

    locale.map(String::as_str).ok_or_else(|| {
        let requested = requested.unwrap_or_default().escape_debug();

        Refusal::unprocessable(format!("there is no content locale `{requested}`"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> Vec<String> {
        vec!["en".to_owned(), "nl".to_owned()]
    }

    #[test]
    fn the_first_configured_locale_is_the_default() {
        assert_eq!(requested_locale(None, &configured()), Ok("en"));
    }

    #[test]
    fn a_configured_locale_is_read_as_spelled() {
        assert_eq!(requested_locale(Some("nl"), &configured()), Ok("nl"));
    }

    #[test]
    fn anything_else_is_refused() {
        for requested in ["", "de", "NL", "Nl", "nl-NL", "en_US", "en,nl", "*", "0", "null"] {
            assert!(requested_locale(Some(requested), &configured()).is_err(), "{requested}");
        }
    }
}
