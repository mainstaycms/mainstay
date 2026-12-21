//! What the admin's navigation and command centre offer one account, and which item the request is at. Pure: the
//! account's holdings and the declared types go in, groups and commands come out (`contract/admin-frame.md`).

use serde::Serialize;

use crate::access::capability::Account;
use crate::content::content_type::ContentType;
use crate::identity::ADMIN_PREFIX;

const CONTENT: &str = "Content";
const GLOBALS: &str = "Globals";
const GO_TO: &str = "Go to";
const CREATE: &str = "Create";

#[derive(Debug, PartialEq, Serialize)]
pub struct Item {
    pub label: String,
    pub href: String,
    pub is_current: bool,
    /// The shapes inside the 16-unit icon box the view draws, which PHP's navigation draws beside each label.
    pub icon: &'static str,
}

const DASHBOARD_ICON: &str = r#"<path d="M3.25 1.75h9.5a1.5 1.5 0 0 1 1.5 1.5v9.5a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5v-9.5a1.5 1.5 0 0 1 1.5-1.5zM5.25 10.75V7.5M8 10.75V5.25M10.75 10.75V8.75" />"#;
const ENTRY_ICON: &str =
    r#"<path d="M9.5 1.75H4.5a1 1 0 0 0-1 1v10.5a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V4.75z" /><path d="M9.5 1.75V4.75h3" />"#;
const TAXONOMY_ICON: &str = r#"<path d="M8.2 1.75H2.5a.75.75 0 0 0-.75.75v5.7c0 .2.08.39.22.53l5.55 5.55a.75.75 0 0 0 1.06 0l5.2-5.2a.75.75 0 0 0 0-1.06L8.73 1.97a.75.75 0 0 0-.53-.22Z" /><circle cx="5.1" cy="5.1" r=".9" />"#;
const MEDIA_ICON: &str = r#"<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" /><circle cx="5.5" cy="6.25" r="1.25" /><path d="m14.25 10.25-3.5-3.5-6.75 6.5" />"#;
const GLOBAL_ICON: &str = r#"<path d="M1.75 4.75h12.5M1.75 11.25h12.5" /><circle cx="6" cy="4.75" r="1.75" /><circle cx="10" cy="11.25" r="1.75" />"#;
const PAGE_ICON: &str = r#"<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" /><path d="M1.75 6.25h12.5" />"#;
const SETTINGS_ICON: &str = r#"<path d="M2.25 4.75h5.5M10.75 4.75h3M2.25 11.25h3M8.25 11.25h5.5" /><circle cx="9.25" cy="4.75" r="1.5" /><circle cx="6.75" cy="11.25" r="1.5" />"#;
const USERS_ICON: &str = r#"<circle cx="6" cy="5.25" r="2.5" /><path d="M1.75 13.75c0-2.5 1.9-4.25 4.25-4.25s4.25 1.75 4.25 4.25M10.75 2.9a2.4 2.4 0 0 1 0 4.7M12.25 9.75c1.2.5 2 1.85 2 4" />"#;
const ROLES_ICON: &str = r#"<path d="M8 1.75 2.75 3.75v4c0 3.1 2.2 5.35 5.25 6.5 3.05-1.15 5.25-3.4 5.25-6.5v-4z" />"#;

#[derive(Debug, PartialEq, Serialize)]
pub struct Group {
    pub name: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub group: &'static str,
    pub href: String,
}

pub struct Navigation {
    pub groups: Vec<Group>,
    pub commands: Vec<Command>,
}

/// The groups and commands for an account. `path` is the request's path, `None` on a screen no item stands for.
pub fn offered(account: &Account, types: &[ContentType], path: Option<&str>) -> Navigation {
    let listed: Vec<&ContentType> = types
        .iter()
        .filter(|content_type| account.may_work_in(content_type))
        .collect();
    let is_content = |content_type: &&&ContentType| !content_type.is_global() && content_type.page_heading.is_none();
    let is_global = |content_type: &&&ContentType| content_type.is_global() && content_type.page_heading.is_none();

    let mut groups = vec![
        group(None, vec![item("Dashboard", ADMIN_PREFIX, DASHBOARD_ICON)]),
        group(
            Some(CONTENT),
            alphabetical(listed.iter().filter(is_content).map(|t| type_item(t))),
        ),
        group(None, vec![item("Media", &format!("{ADMIN_PREFIX}/media"), MEDIA_ICON)]),
        group(
            Some(GLOBALS),
            alphabetical(listed.iter().filter(is_global).map(|t| type_item(t))),
        ),
    ];
    groups.extend(page_groups(&listed));
    groups.push(group(
        None,
        if account.may_manage_settings() {
            vec![item("Settings", &format!("{ADMIN_PREFIX}/settings"), SETTINGS_ICON)]
        } else {
            vec![]
        },
    ));
    groups.push(group(
        None,
        if account.may_manage_users() {
            vec![
                item("Users", &format!("{ADMIN_PREFIX}/users"), USERS_ICON),
                item("Roles", &format!("{ADMIN_PREFIX}/roles"), ROLES_ICON),
            ]
        } else {
            vec![]
        },
    ));
    groups.retain(|group| !group.items.is_empty());

    let commands = commands(&groups, &listed);
    mark_current(&mut groups, path);

    Navigation { groups, commands }
}

fn group(name: Option<&str>, items: Vec<Item>) -> Group {
    Group {
        name: name.map(str::to_owned),
        items,
    }
}

fn item(label: &str, href: &str, icon: &'static str) -> Item {
    Item {
        label: label.to_owned(),
        href: href.to_owned(),
        is_current: false,
        icon,
    }
}

fn type_item(content_type: &ContentType) -> Item {
    item(
        &label_of(content_type),
        &format!("{ADMIN_PREFIX}/{}", content_type.handle),
        icon_of(content_type),
    )
}

fn icon_of(content_type: &ContentType) -> &'static str {
    if content_type.page_heading.is_some() {
        PAGE_ICON
    } else if content_type.is_global() {
        GLOBAL_ICON
    } else if content_type.is_taxonomy() {
        TAXONOMY_ICON
    } else {
        ENTRY_ICON
    }
}

/// An entry type's or taxonomy's plural in words (`blog_posts` is `Blog Posts`); a global is its own label.
fn label_of(content_type: &ContentType) -> String {
    if content_type.is_global() {
        return content_type.label.to_owned();
    }

    content_type
        .plural
        .split('_')
        .map(|word| {
            let mut letters = word.chars();

            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ponytail: declared labels are ASCII, so lower case alone orders them as PHP's accent-free comparison does.
fn alphabetical(items: impl Iterator<Item = Item>) -> Vec<Item> {
    let mut items: Vec<Item> = items.collect();

    items.sort_by_cached_key(|item| item.label.to_lowercase());

    items
}

/// One group for each heading of the types edited as pages, in the order its first type was declared.
fn page_groups(listed: &[&ContentType]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();

    for content_type in listed {
        let Some(heading) = content_type.page_heading else {
            continue;
        };

        match groups.iter_mut().find(|group| group.name.as_deref() == Some(heading)) {
            Some(group) => group.items.push(type_item(content_type)),
            None => groups.push(group(Some(heading), vec![type_item(content_type)])),
        }
    }

    for group in &mut groups {
        group.items = alphabetical(std::mem::take(&mut group.items).into_iter());
    }

    groups
}

/// Every item of the navigation, then a new one of each listed type that is not a global, as declared.
fn commands(groups: &[Group], listed: &[&ContentType]) -> Vec<Command> {
    let go_to = groups.iter().flat_map(|group| &group.items).map(|item| Command {
        id: item.href.clone(),
        label: item.label.clone(),
        group: GO_TO,
        href: item.href.clone(),
    });
    let create = listed
        .iter()
        .filter(|content_type| !content_type.is_global())
        .map(|content_type| Command {
            id: format!("new-{}", content_type.handle),
            label: format!("New {}", content_type.label.to_lowercase()),
            group: CREATE,
            href: format!("{ADMIN_PREFIX}/{}/new", content_type.handle),
        });

    go_to.chain(create).collect()
}

/// Marks the one item whose path is the request's or a prefix of it ending at a `/`, the longest winning; the
/// dashboard only on the admin root.
fn mark_current(groups: &mut [Group], path: Option<&str>) {
    let Some(path) = path.map(collapsed) else {
        return;
    };
    let mut best: Option<(usize, &mut Item)> = None;

    for item in groups.iter_mut().flat_map(|group| &mut group.items) {
        let is_dashboard = item.href == ADMIN_PREFIX;
        let is_match = path == item.href || (!is_dashboard && path.starts_with(&format!("{}/", item.href)));

        if is_match && best.as_ref().is_none_or(|(length, _)| item.href.len() > *length) {
            best = Some((item.href.len(), item));
        }
    }

    if let Some((_, item)) = best {
        item.is_current = true;
    }
}

/// Repeated slashes collapsed and trailing ones dropped, as the request is routed.
fn collapsed(path: &str) -> String {
    let mut out = String::with_capacity(path.len());

    for symbol in path.chars() {
        if symbol != '/' || !out.ends_with('/') {
            out.push(symbol);
        }
    }

    out.trim_end_matches('/').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content_types;

    fn account(role: &[&str], denials: &[&str]) -> Account {
        let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();

        Account {
            role: list(role),
            grants: Vec::new(),
            denials: list(denials),
        }
    }

    fn labels(navigation: &Navigation, name: Option<&str>) -> Vec<String> {
        navigation
            .groups
            .iter()
            .filter(|group| group.name.as_deref() == name)
            .flat_map(|group| group.items.iter().map(|item| item.label.clone()))
            .collect()
    }

    #[test]
    fn an_administrator_is_offered_everything_in_the_contracts_order() {
        let types = content_types::declare();
        let navigation = offered(&account(&["*"], &[]), &types, None);
        let names: Vec<_> = navigation.groups.iter().map(|group| group.name.as_deref()).collect();

        assert_eq!(
            names,
            [
                None,
                Some("Content"),
                None,
                Some("Globals"),
                Some("Showcases"),
                None,
                None
            ]
        );
        assert_eq!(labels(&navigation, Some("Showcases")), ["Showcases"]);
        assert_eq!(
            labels(&navigation, Some("Content"))[..3],
            ["Albums", "Articles", "Blog Posts"]
        );
        assert!(labels(&navigation, Some("Content")).contains(&"People".to_owned()));
    }

    #[test]
    fn a_denial_beats_the_role_and_a_group_with_nothing_is_left_out() {
        let types = content_types::declare();
        let navigation = offered(&account(&["*"], &["edit_blog_posts", "manage_settings"]), &types, None);

        assert!(!labels(&navigation, Some("Content")).contains(&"Blog Posts".to_owned()));
        assert!(
            navigation
                .groups
                .iter()
                .flat_map(|group| &group.items)
                .all(|item| item.label != "Settings")
        );

        let nothing = offered(&account(&[], &[]), &types, None);
        let all: Vec<_> = nothing
            .groups
            .iter()
            .flat_map(|group| &group.items)
            .map(|item| &item.label)
            .collect();

        assert_eq!(all, ["Dashboard", "Media"]);
    }

    #[test]
    fn commands_are_every_item_then_a_new_one_of_each_type_but_globals() {
        let types = content_types::declare();
        let navigation = offered(&account(&["edit_articles", "edit_banner"], &[]), &types, None);
        let described: Vec<_> = navigation
            .commands
            .iter()
            .map(|command| (command.group, command.label.as_str()))
            .collect();

        assert_eq!(
            described,
            [
                ("Go to", "Dashboard"),
                ("Go to", "Articles"),
                ("Go to", "Media"),
                ("Go to", "Banner"),
                ("Create", "New article"),
            ]
        );
    }

    #[test]
    fn the_longest_path_that_is_the_requests_or_its_prefix_is_current() {
        let types = content_types::declare();
        let current = |path| {
            let navigation = offered(&account(&["*"], &[]), &types, Some(path));

            navigation
                .groups
                .iter()
                .flat_map(|group| &group.items)
                .filter(|item| item.is_current)
                .map(|item| item.label.clone())
                .collect::<Vec<_>>()
        };

        assert_eq!(current("/admin"), ["Dashboard"]);
        assert_eq!(current("/admin/"), ["Dashboard"]);
        assert_eq!(current("/admin/settings"), ["Settings"]);
        assert_eq!(current("/admin/settings/x"), ["Settings"]);
        assert_eq!(current("/admin//article//"), ["Articles"]);
        assert!(current("/admin/settingsx").is_empty());
        assert!(current("/admin/account").is_empty());
    }
}
