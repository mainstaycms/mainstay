//! The capability names the declared types derive, and what an account holds of them. Names are
//! compared here, byte for byte, never by a database collation.

use std::collections::HashSet;

use crate::content::content_type::ContentType;

pub const EVERYTHING: &str = "*";
const EDIT: &str = "edit";
const PUBLISH: &str = "publish";
const ENTRY_VERBS: [&str; 6] = [
    EDIT,
    "edit_published",
    "edit_others",
    PUBLISH,
    "delete",
    "delete_others",
];
const EVERY_TYPE: &str = "entries";
/// The names that belong to no entry type.
const OTHER_NAMES: [&str; 7] = [
    "edit_globals",
    "publish_globals",
    "manage_terms",
    "upload_media",
    "edit_others_media",
    "manage_users",
    "manage_settings",
];

/// What an account's role and the account itself allow and deny.
#[derive(Clone, Debug, Default)]
pub struct Account {
    pub role: Vec<String>,
    pub grants: Vec<String>,
    pub denials: Vec<String>,
}

impl Account {
    /// Whether the account holds one of these names. A denial of any of them beats everything; `*`
    /// means something in a role only, since no name asked for here is `*` itself.
    fn holds(&self, names: &[&str]) -> bool {
        let lists = |list: &[String]| list.iter().any(|held| names.contains(&held.as_str()));

        !lists(&self.denials) && (is_everything(&self.role) || lists(&self.role) || lists(&self.grants))
    }

    /// Whether a token limited to `limit` may edit the type, which is what shows its internal fields.
    pub fn may_edit(&self, limit: &[String], content_type: &ContentType) -> bool {
        self.may(EDIT, limit, content_type)
    }

    /// A create puts the entry live at once, so it takes both verbs, each judged on its own.
    pub fn may_create(&self, limit: &[String], content_type: &ContentType) -> bool {
        [EDIT, PUBLISH].iter().all(|verb| self.may(verb, limit, content_type))
    }

    fn may(&self, verb: &str, limit: &[String], content_type: &ContentType) -> bool {
        let names = [name_of(verb, content_type.plural), name_of(verb, EVERY_TYPE)];
        let names = names.each_ref().map(String::as_str);
        let is_within_limit = is_everything(limit) || limit.iter().any(|held| names.contains(&held.as_str()));

        is_within_limit && self.holds(&names)
    }

    /// Whether a token of this account may be given the name. A name nothing derives never is.
    pub fn may_hand_out(&self, name: &str, types: &[ContentType]) -> bool {
        if name == EVERYTHING {
            return is_everything(&self.role) && self.denials.is_empty();
        }

        for verb in ENTRY_VERBS {
            let every = name_of(verb, EVERY_TYPE);

            if name == every {
                let is_denied_for_a_type = types
                    .iter()
                    .any(|content_type| self.denials.contains(&name_of(verb, content_type.plural)));

                return !is_denied_for_a_type && self.holds(&[name]);
            }

            if types
                .iter()
                .any(|content_type| name == name_of(verb, content_type.plural))
            {
                return self.holds(&[name, &every]);
            }
        }

        OTHER_NAMES.contains(&name) && self.holds(&[name])
    }
}

/// Whether the declared types derive the name, `*` included.
pub fn is_derived(name: &str, types: &[ContentType]) -> bool {
    name == EVERYTHING || derived_names(types).any(|derived| derived == name)
}

/// Two types, or a type and a shared name, deriving one name would hand out each other's rights.
pub fn check_names_are_distinct(types: &[ContentType]) -> Result<(), String> {
    let mut seen = HashSet::new();

    match derived_names(types).find(|name| !seen.insert(name.clone())) {
        Some(name) => Err(format!(
            "the capability `{name}` is derived twice; change a type's plural"
        )),
        None => Ok(()),
    }
}

fn derived_names(types: &[ContentType]) -> impl Iterator<Item = String> {
    types
        .iter()
        .map(|content_type| content_type.plural)
        .chain([EVERY_TYPE])
        .flat_map(|noun| ENTRY_VERBS.map(|verb| name_of(verb, noun)))
        .chain(OTHER_NAMES.map(str::to_owned))
}

fn name_of(verb: &str, noun: &str) -> String {
    format!("{verb}_{noun}")
}

fn is_everything(names: &[String]) -> bool {
    names.iter().any(|name| name == EVERYTHING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types() -> Vec<ContentType> {
        vec![
            ContentType::new("memo", "Memo", "memos"),
            ContentType::new("note", "Note", "notes"),
        ]
    }

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn account(role: &[&str], grants: &[&str], denials: &[&str]) -> Account {
        Account {
            role: list(role),
            grants: list(grants),
            denials: list(denials),
        }
    }

    #[test]
    fn editing_needs_the_account_and_the_token_and_no_denial() {
        let memo = &types()[0];
        let may_edit = |account: &Account, limit: &[&str]| account.may_edit(&list(limit), memo);

        let admin = account(&["*"], &[], &[]);
        assert!(may_edit(&admin, &["*"]));
        assert!(may_edit(&admin, &["edit_memos"]));
        assert!(may_edit(&account(&["edit_memos"], &[], &[]), &["edit_entries"]));
        assert!(may_edit(&account(&[], &["edit_entries"], &[]), &["edit_memos"]));

        assert!(!may_edit(&admin, &[]));
        assert!(!may_edit(&admin, &["edit_notes", "publish_memos", "Edit_memos"]));
        assert!(!may_edit(&account(&[], &["*"], &[]), &["*"]));
        assert!(!may_edit(&account(&["*"], &[], &["edit_memos"]), &["*"]));
        assert!(!may_edit(&account(&["*"], &["edit_memos"], &["edit_entries"]), &["*"]));
        assert!(may_edit(&account(&["*"], &[], &["*"]), &["*"]));
    }

    #[test]
    fn creating_needs_edit_and_publish_each_judged_on_its_own() {
        let memo = &types()[0];
        let may_create = |account: &Account, limit: &[&str]| account.may_create(&list(limit), memo);
        let admin = account(&["*"], &[], &[]);
        let writer = account(&["edit_memos"], &["publish_entries"], &[]);

        assert!(may_create(&admin, &["*"]));
        assert!(may_create(&writer, &["edit_entries", "publish_memos"]));

        assert!(!may_create(&admin, &["edit_entries"]));
        assert!(!may_create(&admin, &["publish_entries"]));
        assert!(!may_create(&admin, &["edit_notes", "publish_notes"]));
        assert!(!may_create(&account(&["edit_memos"], &[], &[]), &["*"]));
        assert!(!may_create(&account(&["*"], &[], &["publish_memos"]), &["*"]));
        assert!(!may_create(&account(&["*"], &[], &["publish_entries"]), &["*"]));
        assert!(!may_create(&account(&["*"], &[], &["edit_entries"]), &["*"]));
    }

    #[test]
    fn an_account_hands_out_no_more_than_it_holds() {
        let hands_out = |account: &Account, name: &str| account.may_hand_out(name, &types());
        let admin = account(&["*"], &[], &[]);
        let restricted = account(&["*"], &[], &["edit_notes"]);

        for name in ["*", "edit_entries", "edit_memos", "manage_users"] {
            assert!(hands_out(&admin, name), "{name}");
        }
        assert!(hands_out(&restricted, "edit_memos"));
        assert!(hands_out(&restricted, "publish_entries"));
        assert!(!hands_out(&restricted, "*"));
        assert!(!hands_out(&restricted, "edit_entries"));
        assert!(!hands_out(&restricted, "edit_notes"));
        assert!(!hands_out(&account(&["*"], &[], &["*"]), "*"));
        assert!(!hands_out(&account(&[], &["*"], &[]), "*"));
        assert!(!hands_out(&account(&["edit_memos"], &[], &[]), "edit_entries"));
        assert!(hands_out(&account(&["edit_entries"], &[], &[]), "edit_memos"));

        for name in ["edit_pages", "", "EDIT_MEMOS", "edit_memos "] {
            assert!(!hands_out(&admin, name), "{name}");
        }
    }

    #[test]
    fn a_plural_may_not_derive_a_name_twice() {
        let types = |plural| vec![ContentType::new("memo", "Memo", plural)];

        assert_eq!(check_names_are_distinct(&types("memos")), Ok(()));
        for plural in ["entries", "published_entries", "globals"] {
            assert!(check_names_are_distinct(&types(plural)).is_err(), "{plural}");
        }
    }
}
