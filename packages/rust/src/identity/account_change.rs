//! What the account page asks of an account's own name, email and password, judged before anything is written.
//! Pure: the form and what is stored go in, a change or the reason for refusing it comes out.

use super::{email, password};

const LONGEST_NAME: usize = 255;
const SHORTEST_PASSWORD: usize = 8;

/// The form as sent, every field optional since a client may leave any out.
#[derive(Default)]
pub struct Submitted {
    pub name: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
    pub password_confirmation: Option<String>,
    pub current_password: Option<String>,
}

/// Whether the password is changed, and so which later refusals the form can still meet.
pub struct Asked {
    pub new_password: Option<String>,
    /// The email as typed, trimmed and in lower case, which may be no address.
    pub typed_email: String,
}

/// A change that holds every rule, ready to be written.
pub struct Change {
    pub name: String,
    pub email: String,
    pub new_password: Option<String>,
}

pub const NEEDS_CONFIRMATION: &str = "The new password and its confirmation are not the same.";
pub const WRONG_CURRENT_PASSWORD: &str = "That is not your current password.";
pub const NEEDS_NAME: &str = "Enter a name of at most 255 characters.";
pub const NEEDS_EMAIL: &str = "Enter an email address.";
pub const EMAIL_TAKEN: &str = "That email address is taken.";
pub const PASSWORD_RULES: &str = "Choose a password of at least 8 characters.";

/// What the form asks of the password, judged first and never against the current one: a new password is none where
/// it is empty, or blank and confirmed alike; otherwise it is confirmed.
pub fn asked(form: &Submitted) -> Result<Asked, &'static str> {
    let typed_email = form
        .email
        .as_deref()
        .map(email::trimmed)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let confirmation = form.password_confirmation.as_deref().unwrap_or_default();
    let new_password = match form.password.as_deref().filter(|typed| !typed.is_empty()) {
        None => None,
        Some(typed) if password::is_blank(typed) && typed == confirmation => None,
        Some(typed) if typed == confirmation => Some(typed.to_owned()),
        Some(_) => return Err(NEEDS_CONFIRMATION),
    };

    Ok(Asked {
        new_password,
        typed_email,
    })
}

/// Whether the current password is what proves this change: a new password, or an email other than the stored one.
pub fn needs_current_password(asked: &Asked, stored_email: &str) -> bool {
    asked.new_password.is_some() || asked.typed_email != stored_email
}

/// The rest of the rules, once the current password has been looked at. Whether the email is another account's is
/// the store's to say.
pub fn checked(form: &Submitted, asked: Asked) -> Result<Change, &'static str> {
    let name = form.name.as_deref().map(email::trimmed).unwrap_or_default();

    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(NEEDS_NAME);
    }

    let Some(email) = email::normalized(&asked.typed_email) else {
        return Err(NEEDS_EMAIL);
    };

    if asked
        .new_password
        .as_ref()
        .is_some_and(|chosen| chosen.chars().count() < SHORTEST_PASSWORD)
    {
        return Err(PASSWORD_RULES);
    }

    Ok(Change {
        name: name.to_owned(),
        email,
        new_password: asked.new_password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str, email: &str, password: &str, confirmation: &str) -> Submitted {
        Submitted {
            name: Some(name.to_owned()),
            email: Some(email.to_owned()),
            password: Some(password.to_owned()),
            password_confirmation: Some(confirmation.to_owned()),
            current_password: None,
        }
    }

    #[test]
    fn an_empty_password_is_none_whatever_it_is_confirmed_with_and_a_blank_one_only_when_confirmed_alike() {
        assert!(
            asked(&form("n", "a@b.co", "", "anything"))
                .unwrap()
                .new_password
                .is_none()
        );
        assert!(
            asked(&form("n", "a@b.co", "   ", "   "))
                .unwrap()
                .new_password
                .is_none()
        );
        assert_eq!(asked(&form("n", "a@b.co", "   ", "")).err(), Some(NEEDS_CONFIRMATION));
    }

    #[test]
    fn a_new_password_is_taken_exactly_as_sent_and_must_be_confirmed() {
        let chosen = asked(&form("n", "a@b.co", "  spaces kept  ", "  spaces kept  ")).unwrap();

        assert_eq!(chosen.new_password.as_deref(), Some("  spaces kept  "));
        assert_eq!(
            asked(&form("n", "a@b.co", "abcdefgh", "abcdefgi")).err(),
            Some(NEEDS_CONFIRMATION)
        );
    }

    #[test]
    fn the_current_password_is_needed_for_a_new_password_or_another_email_only() {
        let same = asked(&form("n", " A@B.co ", "", "")).unwrap();
        let moved = asked(&form("n", "c@b.co", "", "")).unwrap();
        let chosen = asked(&form("n", "a@b.co", "abcdefgh", "abcdefgh")).unwrap();

        assert!(!needs_current_password(&same, "a@b.co"));
        assert!(needs_current_password(&moved, "a@b.co"));
        assert!(needs_current_password(&chosen, "a@b.co"));
    }

    #[test]
    fn the_name_the_address_and_the_length_of_a_password_are_held_to_their_rules() {
        let change = |form: Submitted| asked(&form).and_then(|asked| checked(&form, asked));

        assert_eq!(change(form("  Pat  ", "A@B.co", "", "")).unwrap().name, "Pat");
        assert_eq!(change(form(" \t ", "a@b.co", "", "")).err(), Some(NEEDS_NAME));
        assert_eq!(change(form(&"x".repeat(256), "a@b.co", "", "")).err(), Some(NEEDS_NAME));
        assert_eq!(change(form("n", "no address", "", "")).err(), Some(NEEDS_EMAIL));
        assert_eq!(
            change(form("n", "a@b.co", "seven c", "seven c")).err(),
            Some(PASSWORD_RULES)
        );
        assert!(change(form("n", "a@b.co", "eight ch", "eight ch")).is_ok());
    }
}
