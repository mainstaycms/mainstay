//! What a signed-in page of the admin is drawn with: the account, its navigation and commands, the title and the
//! breadcrumb. A screen's own data goes beside it in the view's.

use serde::Serialize;

use super::navigation::{self, Command, Group};
use crate::access::holdings;
use crate::content;
use crate::identity::ADMIN_PREFIX;
use crate::identity::user::User;

/// The site's home in the default locale, whose prefix is none.
const WEBSITE: &str = "/";

#[derive(Serialize)]
pub struct Crumb {
    pub label: &'static str,
    /// None for the page the trail ends at.
    pub href: Option<String>,
}

impl Crumb {
    pub fn here(label: &'static str) -> Self {
        Self { label, href: None }
    }

    pub fn to(label: &'static str, path: &str) -> Self {
        Self {
            label,
            href: Some(format!("{ADMIN_PREFIX}{path}")),
        }
    }
}

#[derive(Serialize)]
pub struct Frame {
    pub name: String,
    pub email: String,
    /// The first letters of the name's first two words, in capitals, which the user menu shows in a badge.
    pub initials: String,
    pub website: &'static str,
    pub title: Option<&'static str>,
    pub breadcrumb: Vec<Crumb>,
    pub groups: Vec<Group>,
    pub commands: Vec<Command>,
}

impl Frame {
    /// The frame for an account's page. `path` is the request's, for the navigation's current item; a screen no
    /// item stands for passes none.
    pub async fn of(
        user: &User,
        path: Option<&str>,
        title: Option<&'static str>,
        breadcrumb: Vec<Crumb>,
    ) -> laravel::Result<Self> {
        let account = holdings::of(user.id).await?.unwrap_or_default();
        let navigation = navigation::offered(&account, content::types(), path);

        Ok(Self {
            name: user.name.clone(),
            email: user.email.clone(),
            initials: initials_of(&user.name),
            website: WEBSITE,
            title,
            breadcrumb,
            groups: navigation.groups,
            commands: navigation.commands,
        })
    }
}

fn initials_of(name: &str) -> String {
    name.split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::initials_of;

    #[test]
    fn the_initials_are_the_first_letters_of_up_to_two_words_in_capitals() {
        assert_eq!(initials_of("Fay Frame"), "FF");
        assert_eq!(initials_of("  zoë  日本語  third "), "Z日");
        assert_eq!(initials_of("<Viewer>"), "<");
        assert_eq!(initials_of(""), "");
    }
}
