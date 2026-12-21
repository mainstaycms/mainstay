//! The capability names the declared types derive, and what an account holds of them. Names are
//! compared here, byte for byte, never by a database collation.

use std::collections::HashSet;

use crate::content::content_type::{ContentType, Shape};

pub const EVERYTHING: &str = "*";
const EDIT: &str = "edit";
const EDIT_PUBLISHED: &str = "edit_published";
const EDIT_OTHERS: &str = "edit_others";
const PUBLISH: &str = "publish";
const DELETE: &str = "delete";
const DELETE_OTHERS: &str = "delete_others";
const MANAGE: &str = "manage";
const ENTRY_VERBS: [&str; 6] = [EDIT, EDIT_PUBLISHED, EDIT_OTHERS, PUBLISH, DELETE, DELETE_OTHERS];
const GLOBAL_VERBS: [&str; 2] = [EDIT, PUBLISH];
const TAXONOMY_VERBS: [&str; 1] = [MANAGE];
const SHAPES: [Shape; 3] = [Shape::Entry, Shape::Global, Shape::Taxonomy];
const EVERY_ENTRY_TYPE: &str = "entries";
const EVERY_GLOBAL: &str = "globals";
const EVERY_TAXONOMY: &str = "terms";
/// The names that belong to no type.
const MANAGE_USERS: &str = "manage_users";
const MANAGE_SETTINGS: &str = "manage_settings";
const OTHER_NAMES: [&str; 4] = ["upload_media", "edit_others_media", MANAGE_USERS, MANAGE_SETTINGS];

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

    /// An update puts the change live at once, and every entry here is live, so it takes three
    /// verbs, and a fourth where the entry is someone else's. Each is judged on its own.
    pub fn may_update(&self, limit: &[String], content_type: &ContentType, is_own: bool) -> bool {
        let verbs = [EDIT, EDIT_PUBLISHED, PUBLISH];

        verbs.iter().all(|verb| self.may(verb, limit, content_type))
            && (is_own || self.may(EDIT_OTHERS, limit, content_type))
    }

    /// A delete asks for no `edit`: trashing is not editing.
    pub fn may_delete(&self, limit: &[String], content_type: &ContentType, is_own: bool) -> bool {
        self.may(DELETE, limit, content_type) && (is_own || self.may(DELETE_OTHERS, limit, content_type))
    }

    /// A write to a global puts it live at once, so it takes both verbs, each judged on its own.
    pub fn may_write_global(&self, limit: &[String], global: &ContentType) -> bool {
        GLOBAL_VERBS.iter().all(|verb| self.may(verb, limit, global))
    }

    /// Saving, reading and discarding a draft take `edit`; a live entry's, `edit_published` too.
    /// Another account's takes `edit_others`.
    pub fn may_save_draft(
        &self,
        limit: &[String],
        content_type: &ContentType,
        is_of_live_entry: bool,
        is_own: bool,
    ) -> bool {
        self.may(EDIT, limit, content_type)
            && (!is_of_live_entry || self.may(EDIT_PUBLISHED, limit, content_type))
            && (is_own || self.may(EDIT_OTHERS, limit, content_type))
    }

    /// Publishing takes `publish` and no `edit`, so it is a right of its own.
    pub fn may_publish_draft(&self, limit: &[String], content_type: &ContentType, is_own: bool) -> bool {
        self.may(PUBLISH, limit, content_type) && (is_own || self.may(EDIT_OTHERS, limit, content_type))
    }

    fn may(&self, verb: &str, limit: &[String], content_type: &ContentType) -> bool {
        // A term takes `manage` for whatever is asked of an entry, so no entry capability writes
        // or shows one, and whose it is never matters.
        let verb = if content_type.is_taxonomy() { MANAGE } else { verb };
        let names = [
            name_of(verb, content_type.plural),
            name_of(verb, every_noun(content_type.shape)),
        ];
        let names = names.each_ref().map(String::as_str);
        let is_within_limit = is_everything(limit) || limit.iter().any(|held| names.contains(&held.as_str()));

        is_within_limit && self.holds(&names)
    }

    /// Whether the admin lists the type to this account: it edits the entries or the global, or manages the terms.
    pub fn may_work_in(&self, content_type: &ContentType) -> bool {
        self.may(EDIT, &[EVERYTHING.to_owned()], content_type)
    }

    pub fn may_manage_settings(&self) -> bool {
        self.holds(&[MANAGE_SETTINGS])
    }

    pub fn may_manage_users(&self) -> bool {
        self.holds(&[MANAGE_USERS])
    }

    /// Whether this account may hand out everything the other holds, through its role and its grants, as an
    /// invitation does. A name no type derives gives nothing, so it is not counted.
    pub fn covers(&self, other: &Account, types: &[ContentType]) -> bool {
        other
            .role
            .iter()
            .chain(&other.grants)
            .all(|name| !is_derived(name, types) || self.may_hand_out(name, types))
    }

    /// Whether a token of this account may be given the name. A name nothing derives never is.
    pub fn may_hand_out(&self, name: &str, types: &[ContentType]) -> bool {
        if name == EVERYTHING {
            return is_everything(&self.role) && self.denials.is_empty();
        }

        for shape in SHAPES {
            for verb in verbs(shape) {
                let every = name_of(verb, every_noun(shape));
                let of_shape = || types.iter().filter(|content_type| content_type.shape == shape);

                if name == every {
                    let is_denied_for_a_type =
                        of_shape().any(|content_type| self.denials.contains(&name_of(verb, content_type.plural)));

                    return !is_denied_for_a_type && self.holds(&[name]);
                }

                if of_shape().any(|content_type| name == name_of(verb, content_type.plural)) {
                    return self.holds(&[name, &every]);
                }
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
    SHAPES
        .into_iter()
        .flat_map(move |shape| {
            types
                .iter()
                .filter(move |content_type| content_type.shape == shape)
                .map(|content_type| content_type.plural)
                .chain([every_noun(shape)])
                .flat_map(move |noun| verbs(shape).iter().map(move |verb| name_of(verb, noun)))
        })
        .chain(OTHER_NAMES.map(str::to_owned))
}

fn verbs(shape: Shape) -> &'static [&'static str] {
    match shape {
        Shape::Entry => &ENTRY_VERBS,
        Shape::Global => &GLOBAL_VERBS,
        Shape::Taxonomy => &TAXONOMY_VERBS,
    }
}

/// The noun of the name that stands for every type of the shape, as in `edit_entries`.
fn every_noun(shape: Shape) -> &'static str {
    match shape {
        Shape::Entry => EVERY_ENTRY_TYPE,
        Shape::Global => EVERY_GLOBAL,
        Shape::Taxonomy => EVERY_TAXONOMY,
    }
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
    fn updating_needs_three_verbs_and_edit_others_on_an_entry_that_is_not_its_own() {
        let memo = &types()[0];
        let may_update = |account: &Account, limit: &[&str], is_own| account.may_update(&list(limit), memo, is_own);
        let admin = account(&["*"], &[], &[]);
        let verbs = ["edit_memos", "edit_published_memos", "publish_memos"];

        assert!(may_update(&admin, &["*"], false));
        assert!(may_update(&admin, &verbs, true));
        assert!(!may_update(&admin, &verbs, false));
        assert!(may_update(
            &admin,
            &[verbs[0], verbs[1], verbs[2], "edit_others_entries"],
            false
        ));
        assert!(!may_update(&admin, &["edit_memos", "publish_memos"], true));
        assert!(!may_update(&admin, &["edit_entries", "edit_published_entries"], true));
        assert!(!may_update(
            &account(&["*"], &[], &["edit_published_memos"]),
            &["*"],
            true
        ));
        assert!(!may_update(
            &account(&["*"], &[], &["edit_others_entries"]),
            &["*"],
            false
        ));
        assert!(may_update(&account(&["*"], &[], &["edit_others_notes"]), &["*"], false));
    }

    #[test]
    fn deleting_needs_delete_and_delete_others_on_an_entry_that_is_not_its_own() {
        let memo = &types()[0];
        let may_delete = |account: &Account, limit: &[&str], is_own| account.may_delete(&list(limit), memo, is_own);
        let admin = account(&["*"], &[], &[]);

        assert!(may_delete(&admin, &["delete_memos"], true));
        assert!(!may_delete(&admin, &["delete_memos"], false));
        assert!(may_delete(&admin, &["delete_entries", "delete_others_memos"], false));
        assert!(!may_delete(&admin, &["edit_memos", "publish_memos"], true));
        assert!(!may_delete(&account(&["*"], &[], &["delete_memos"]), &["*"], true));
        assert!(may_delete(&account(&["*"], &[], &["edit_entries"]), &["*"], true));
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
    fn a_global_is_written_with_edit_and_publish_named_by_its_handle_or_every_global() {
        let banner = ContentType::global("banner", "Banner");
        let may_write = |account: &Account, limit: &[&str]| account.may_write_global(&list(limit), &banner);
        let admin = account(&["*"], &[], &[]);

        assert!(may_write(&admin, &["*"]));
        assert!(may_write(&admin, &["edit_banner", "publish_banner"]));
        assert!(may_write(&admin, &["edit_globals", "publish_globals"]));
        assert!(may_write(&account(&["edit_banner"], &["publish_globals"], &[]), &["*"]));

        assert!(!may_write(&admin, &["edit_banner"]));
        assert!(!may_write(&admin, &["edit_entries", "publish_entries"]));
        assert!(!may_write(
            &account(&["edit_entries", "publish_entries"], &[], &[]),
            &["*"]
        ));
        assert!(!may_write(&account(&["*"], &[], &["publish_banner"]), &["*"]));
        assert!(!may_write(&account(&["*"], &[], &["edit_globals"]), &["*"]));
        assert!(may_write(
            &account(&["*"], &[], &["edit_entries", "publish_entries"]),
            &["*"]
        ));
    }

    #[test]
    fn a_global_s_names_are_handed_out_as_an_entry_type_s_and_no_other_verb_exists() {
        let types = vec![
            ContentType::new("memo", "Memo", "memos"),
            ContentType::global("banner", "Banner"),
        ];
        let hands_out = |account: &Account, name: &str| account.may_hand_out(name, &types);
        let admin = account(&["*"], &[], &[]);

        for name in ["edit_banner", "publish_banner", "edit_globals", "publish_globals"] {
            assert!(hands_out(&admin, name), "{name}");
            assert!(is_derived(name, &types), "{name}");
        }
        for name in [
            "edit_banners",
            "delete_banner",
            "edit_published_banner",
            "delete_globals",
            "edit_others_globals",
        ] {
            assert!(!hands_out(&admin, name), "{name}");
            assert!(!is_derived(name, &types), "{name}");
        }
        assert!(hands_out(&account(&["edit_globals"], &[], &[]), "edit_banner"));
        assert!(!hands_out(&account(&["edit_banner"], &[], &[]), "edit_globals"));
        assert!(!hands_out(&account(&["*"], &[], &["edit_banner"]), "edit_globals"));
        assert!(hands_out(&account(&["*"], &[], &["edit_banner"]), "publish_globals"));
    }

    #[test]
    fn a_term_is_written_and_its_internals_seen_with_manage_alone() {
        let types = vec![
            ContentType::taxonomy("tag", "Tag", "tags"),
            ContentType::new("memo", "Memo", "memos"),
        ];
        let tag = &types[0];
        let admin = account(&["*"], &[], &[]);
        let may_all = |account: &Account, limit: &[&str]| {
            let limit = list(limit);

            [
                account.may_edit(&limit, tag),
                account.may_create(&limit, tag),
                account.may_update(&limit, tag, false),
                account.may_delete(&limit, tag, false),
            ]
        };

        for limit in [["*"], ["manage_tags"], ["manage_terms"]] {
            assert_eq!(may_all(&admin, &limit), [true; 4], "{limit:?}");
        }
        assert_eq!(
            may_all(&account(&["manage_terms"], &[], &["edit_entries"]), &["manage_tags"]),
            [true; 4]
        );
        let entry_names = ["edit_entries", "publish_entries", "delete_entries", "edit_tags"];
        assert_eq!(may_all(&admin, &entry_names), [false; 4]);
        assert_eq!(may_all(&account(&["edit_entries"], &[], &[]), &["*"]), [false; 4]);
        assert_eq!(may_all(&account(&["*"], &[], &["manage_tags"]), &["*"]), [false; 4]);
        assert_eq!(may_all(&account(&["*"], &[], &["manage_terms"]), &["*"]), [false; 4]);
        assert!(!account(&["manage_terms"], &[], &[]).may_edit(&list(&["*"]), &types[1]));

        for name in ["manage_tags", "manage_terms"] {
            assert!(admin.may_hand_out(name, &types), "{name}");
        }
        assert!(!admin.may_hand_out("edit_tags", &types));
        assert!(!is_derived("delete_terms", &types));
        assert!(!account(&["*"], &[], &["manage_tags"]).may_hand_out("manage_terms", &types));
        assert!(account(&["manage_terms"], &[], &[]).may_hand_out("manage_tags", &types));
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
