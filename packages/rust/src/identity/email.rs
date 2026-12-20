//! An email as accounts store it: trimmed of any Unicode whitespace, lowercased, and a bare ASCII address.

const LONGEST: usize = 255;
const LONGEST_LOCAL_PART: usize = 64;
const LONGEST_LABEL: usize = 63;
const LOCAL_SYMBOLS: &str = "!#$%&'*+/=?^_`{|}~-";

/// `None` for text that is no address. The check is the RFC's plain form: dot-separated atoms, then host labels.
pub fn normalized(typed: &str) -> Option<String> {
    let email = trimmed(typed);
    let (local, domain) = email.rsplit_once('@')?;
    let is_address = email.len() <= LONGEST && is_local_part(local) && is_domain(domain);

    is_address.then(|| email.to_ascii_lowercase())
}

/// What Laravel's `TrimStrings` takes off: white space and three invisible characters; and NUL, which the PHP app's
/// input drops, so an email is the same address in every app.
pub fn trimmed(typed: &str) -> &str {
    typed.trim_matches(|symbol: char| {
        symbol.is_whitespace() || matches!(symbol, '\u{200b}' | '\u{200e}' | '\u{feff}' | '\0')
    })
}

fn is_local_part(local: &str) -> bool {
    local.len() <= LONGEST_LOCAL_PART
        && local.split('.').all(|atom| {
            !atom.is_empty()
                && atom
                    .chars()
                    .all(|symbol| symbol.is_ascii_alphanumeric() || LOCAL_SYMBOLS.contains(symbol))
        })
}

fn is_domain(domain: &str) -> bool {
    domain.split('.').all(|label| {
        (1..=LONGEST_LABEL).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|symbol| symbol.is_ascii_alphanumeric() || symbol == '-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_trimmed_and_lowercased() {
        assert_eq!(
            normalized("  Sam.Session+x@Example.TEST \u{a0}\n").as_deref(),
            Some("sam.session+x@example.test")
        );
    }

    #[test]
    fn what_laravel_trims_is_trimmed_and_nothing_else_is_lowered() {
        for typed in ["\u{200b}A@B.CO\u{200e}", "\u{feff}a@b.co\0", "\u{3000}a@b.co\u{2003}"] {
            assert_eq!(normalized(typed).as_deref(), Some("a@b.co"), "{typed:?}");
        }
        for typed in ["sess\u{130}on@b.co", "sessi\u{212a}n@b.co"] {
            assert_eq!(normalized(typed), None, "{typed:?}");
        }
    }

    #[test]
    fn what_is_no_address_is_refused() {
        let long = format!("{}@example.test", "a".repeat(250));

        for bad in [
            "",
            "plain",
            "@example.test",
            "a@",
            "a b@example.test",
            "a@exa mple.test",
            ".a@example.test",
            "a..b@example.test",
            "a@-example.test",
            "a@example..test",
            "a@example.test.",
            "a<b>@example.test",
            "a\r\nb@example.test",
            "é@example.test",
            "a@exämple.test",
            "a@b@c@",
            long.as_str(),
        ] {
            assert_eq!(normalized(bad), None, "{bad:?}");
        }
    }
}
