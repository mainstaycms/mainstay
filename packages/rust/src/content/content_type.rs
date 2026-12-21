use laravel::prelude::*;
use serde_json::{Value, json};

use super::field::{Field, FieldKind, TEXT_MAX_LENGTH};
use super::media::kind::DOCUMENT_KINDS;
use super::media::size::FRACTION_MARK;
use super::paths::route::{self, Route};
use super::value::takes;

const RESERVED_FIELD_NAMES: [&str; 15] = [
    "id",
    "type",
    "locale",
    "uri",
    "created_at",
    "updated_at",
    "deleted_at",
    "site_id",
    "parent_id",
    "owner_id",
    "published_by",
    "template",
    "missing",
    "title",
    "content",
];
const RESERVED_HANDLES: [&str; 13] = [
    "sites",
    "uris",
    "migrations",
    "agent_conversations",
    "agent_conversation_messages",
    "media",
    "login",
    "logout",
    "users",
    "roles",
    "account",
    "dashboard",
    "settings",
];
const RESERVED_HANDLE_PREFIX: &str = "mainstay_";
const RESERVED_HANDLE_SUFFIXES: [&str; 2] = ["_locales", "_entries"];
// MySQL refuses identifiers past 64 characters, and a handle's longest index name adds 15...
const LONGEST_HANDLE: usize = 48;
const LONGEST_COLUMN: usize = 63;

/// What a type holds: many entries, or one record that is written and never created or trashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Entry,
    Global,
    /// An entry type whose entries are terms, which terms fields hold.
    Taxonomy,
}

/// A content type. The implicit `title` and `content` are not among its declared fields.
#[derive(Clone, Debug, PartialEq)]
pub struct ContentType {
    pub handle: &'static str,
    pub label: &'static str,
    pub shape: Shape,
    /// The noun of the type's capabilities, as in `edit_<plural>`; a global's is its handle.
    pub plural: &'static str,
    /// Whether nobody, a caller without a token, may read it.
    pub is_public: bool,
    /// What its entries' paths are built from; they have none without it.
    pub route: Option<Route>,
    /// The blocks its content holds at its top level, by handle.
    pub blocks: &'static [&'static str],
    pub declared_fields: Vec<Field>,
    /// The navigation heading of a type the admin edits as a page, which is listed under it and not under
    /// Content or Globals.
    pub page_heading: Option<&'static str>,
}

impl ContentType {
    /// A private type until it says [`ContentType::public`].
    pub fn new(handle: &'static str, label: &'static str, plural: &'static str) -> Self {
        Self {
            handle,
            label,
            shape: Shape::Entry,
            plural,
            is_public: false,
            route: None,
            blocks: &[],
            declared_fields: Vec::new(),
            page_heading: None,
        }
    }

    /// A global: one record, with no `title`, whose capabilities are named by its handle. Private
    /// until it says [`ContentType::public`].
    pub fn global(handle: &'static str, label: &'static str) -> Self {
        Self {
            shape: Shape::Global,
            ..Self::new(handle, label, handle)
        }
    }

    /// A taxonomy: an entry type in every way but who may write it, and that terms fields hold it.
    pub fn taxonomy(handle: &'static str, label: &'static str, plural: &'static str) -> Self {
        Self {
            shape: Shape::Taxonomy,
            ..Self::new(handle, label, plural)
        }
    }

    pub fn is_global(&self) -> bool {
        self.shape == Shape::Global
    }

    pub fn is_taxonomy(&self) -> bool {
        self.shape == Shape::Taxonomy
    }

    /// The blocks its content holds, by handle (`blocks::Block`).
    pub fn blocks(mut self, handles: &'static [&'static str]) -> Self {
        self.blocks = handles;
        self
    }

    /// Edited as a page of the admin, under a navigation heading of its own.
    pub fn as_page(mut self, heading: &'static str) -> Self {
        self.page_heading = Some(heading);
        self
    }

    pub fn public(mut self) -> Self {
        self.is_public = true;
        self
    }

    /// Gives each entry a path in every locale it is written in, built from the one pattern.
    pub fn route(mut self, pattern: &'static str) -> Self {
        self.route = Some(Route::Everywhere(pattern));
        self
    }

    /// As [`ContentType::route`], with a pattern for each content locale.
    pub fn route_per_locale(mut self, patterns: &'static [(&'static str, &'static str)]) -> Self {
        self.route = Some(Route::PerLocale(patterns));
        self
    }

    /// Whether the field's value is a segment of the entry's path.
    pub fn is_in_path(&self, field: &str) -> bool {
        self.route.is_some_and(|route| route.placeholders().contains(&field))
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.declared_fields.extend(fields);
        self
    }

    /// `title` and `content` first where the type has them, then the declared fields, which is the order of every
    /// payload.
    pub fn all_fields(&self) -> impl Iterator<Item = Field> {
        let implicit = (!self.is_global()).then(|| [Field::title(), Field::content(self.blocks)]);

        implicit
            .into_iter()
            .flatten()
            .chain(self.declared_fields.iter().copied())
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_handle(self.handle)?;
        validate_plural(self.plural)?;

        for (position, field) in self.declared_fields.iter().enumerate() {
            validate_field(field)?;
            validate_column(field)?;

            let is_taken = self.declared_fields[..position]
                .iter()
                .any(|earlier| earlier.name.snake() == field.name.snake());

            if is_taken {
                return Err(format!("field `{}` is stored in a column already taken", field.name));
            }
        }

        route::validate(self)
    }

    /// The type as the contract's type format writes it.
    pub fn contract_form(&self) -> Value {
        let fields: Vec<Value> = self.declared_fields.iter().map(Field::contract_form).collect();

        if self.is_global() {
            return json!({
                "handle": self.handle,
                "label": self.label,
                "shape": "global",
                "public": self.is_public,
                "fields": fields,
            });
        }

        let mut form = json!({
            "handle": self.handle,
            "label": self.label,
            "plural": self.plural,
            "public": self.is_public,
            "fields": fields,
        });

        if self.is_taxonomy() {
            form["shape"] = json!("taxonomy");
        }

        if let Some(route) = self.route {
            form["route"] = route.contract_form();
        }

        if !self.blocks.is_empty() {
            form["blocks"] = json!(self.blocks);
        }

        form
    }
}

pub fn validate_all(types: &[ContentType]) -> Result<(), String> {
    for (position, content_type) in types.iter().enumerate() {
        content_type.validate()?;

        if types[..position]
            .iter()
            .any(|earlier| earlier.handle == content_type.handle)
        {
            return Err(format!("type `{}` is declared twice", content_type.handle));
        }

        validate_targets(content_type.handle, &content_type.declared_fields, types)?;
        validate_terms(content_type, types)?;
    }

    Ok(())
}

/// A relation points at declared entry types, each named once.
pub(super) fn validate_targets(owner: &str, fields: &[Field], types: &[ContentType]) -> Result<(), String> {
    for field in fields {
        let FieldKind::Relation(relation) = field.kind else {
            continue;
        };
        let is_entry_type = |handle| {
            types
                .iter()
                .any(|target| target.handle == handle && !target.is_global())
        };
        let is_named_once = |position: usize| !relation.to[..position].contains(&relation.to[position]);

        let is_valid = !relation.to.is_empty()
            && (0..relation.to.len()).all(|position| is_entry_type(relation.to[position]) && is_named_once(position));

        if !is_valid {
            return Err(format!(
                "relation `{}` of `{owner}` must name declared entry types, each once",
                field.name
            ));
        }
    }

    Ok(())
}

/// A terms field names a declared taxonomy, one field to each, is shared by every locale, and is
/// held by an entry type or a taxonomy only.
fn validate_terms(content_type: &ContentType, types: &[ContentType]) -> Result<(), String> {
    let mut taken = Vec::new();

    for field in &content_type.declared_fields {
        let FieldKind::Terms(terms) = field.kind else {
            continue;
        };
        let of = terms.to[0];
        let is_taxonomy = types
            .iter()
            .any(|target| target.handle == of && target.shape == Shape::Taxonomy);

        if content_type.is_global() || field.is_localized || !is_taxonomy || taken.contains(&of) {
            return Err(format!(
                "terms field `{}` of `{}` must be a shared field of an entry type, the only one naming a declared taxonomy",
                field.name, content_type.handle
            ));
        }

        taken.push(of);
    }

    Ok(())
}

pub(super) fn is_snake_case(name: &str) -> bool {
    let mut characters = name.chars();

    characters.next().is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn validate_plural(plural: &str) -> Result<(), String> {
    if !is_snake_case(plural) {
        return Err(format!("plural `{plural}` is not lower snake_case"));
    }

    Ok(())
}

fn validate_handle(handle: &str) -> Result<(), String> {
    if !is_snake_case(handle) {
        return Err(format!("handle `{handle}` is not lower snake_case"));
    }

    if handle.len() > LONGEST_HANDLE {
        return Err(format!("handle `{handle}` is longer than {LONGEST_HANDLE} characters"));
    }

    let is_reserved = RESERVED_HANDLES.contains(&handle)
        || handle.starts_with(RESERVED_HANDLE_PREFIX)
        || RESERVED_HANDLE_SUFFIXES.iter().any(|suffix| handle.ends_with(suffix));

    if is_reserved {
        return Err(format!("handle `{handle}` is reserved"));
    }

    Ok(())
}

/// What holds of a field wherever its value is a column of a type's tables.
fn validate_column(field: &Field) -> Result<(), String> {
    let name = field.name;

    if RESERVED_FIELD_NAMES.contains(&name.snake().as_str()) {
        return Err(format!("field name `{name}` is reserved"));
    }

    if name.snake().len() > LONGEST_COLUMN {
        return Err(format!("field name `{name}` is too long for a column"));
    }

    Ok(())
}

/// What holds of a field of a type and of a block alike.
pub(super) fn validate_field(field: &Field) -> Result<(), String> {
    let name = field.name;
    let mut characters = name.chars();
    let starts_with_letter = characters.next().is_some_and(|first| first.is_ascii_lowercase());
    let is_camel_case = characters.all(|c| c.is_ascii_alphanumeric());

    if !starts_with_letter || !is_camel_case {
        return Err(format!("field name `{name}` is not camelCase"));
    }

    if field.kind == FieldKind::Select(&[]) {
        return Err(format!("select field `{name}` lists no options"));
    }

    if let FieldKind::Select(options) = field.kind
        && options.iter().any(|option| option.chars().count() > TEXT_MAX_LENGTH)
    {
        return Err(format!(
            "select field `{name}` has an option longer than {TEXT_MAX_LENGTH} characters"
        ));
    }

    validate_bounds(field)?;
    validate_media(field)?;

    if (field.kind.relation().is_some() || field.kind.is_media()) && field.default.is_some() {
        return Err(format!("`{name}` holds ids, so it can't have a default"));
    }

    if let Some(default) = field.default
        && !takes(*field, &default.to_json())
    {
        return Err(format!("field `{name}` has a default it does not take"));
    }

    Ok(())
}

/// An image field names at least one size, each a width, or a width and a height, of 1 or more; a
/// file field accepts extensions the library takes.
fn validate_media(field: &Field) -> Result<(), String> {
    let name = field.name;
    let is_valid = match field.kind {
        FieldKind::Image(sizes) => {
            !sizes.is_empty()
                && sizes.iter().enumerate().all(|(position, (size, dimensions))| {
                    !size.contains(FRACTION_MARK)
                        && (1..=2).contains(&dimensions.len())
                        && !dimensions.contains(&0)
                        && sizes[..position].iter().all(|(earlier, _)| earlier != size)
                })
        }
        FieldKind::File(accept) => accept
            .iter()
            .all(|extension| DOCUMENT_KINDS.iter().any(|kind| kind.extension == *extension)),
        _ => true,
    };

    if !is_valid {
        return Err(format!("field `{name}` can't have the sizes or extensions it declares"));
    }

    Ok(())
}

fn validate_bounds(field: &Field) -> Result<(), String> {
    let name = field.name;
    let bounds = [field.minimum, field.maximum].into_iter().flatten();
    let is_whole = bounds.clone().all(|bound| bound.fract() == 0.0);
    let is_ordered = field
        .minimum
        .zip(field.maximum)
        .is_none_or(|(minimum, maximum)| minimum <= maximum);
    let is_valid = match field.kind {
        FieldKind::Text => {
            field.minimum.is_none() && is_whole && (1..=TEXT_MAX_LENGTH).contains(&field.max_characters())
        }
        FieldKind::Integer => is_whole,
        FieldKind::Number => bounds.clone().all(f64::is_finite),
        _ => bounds.count() == 0,
    };

    if !is_valid || !is_ordered {
        return Err(format!("field `{name}` can't have the min or max it declares"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declare(handle: &'static str, field_names: &[&'static str]) -> ContentType {
        ContentType::new(handle, "Label", "labels").fields(field_names.iter().map(|name| Field::text(name).optional()))
    }

    #[test]
    fn a_well_formed_declaration_is_valid() {
        assert_eq!(declare("blog_post", &["slug", "readingMinutes"]).validate(), Ok(()));
    }

    #[test]
    fn the_sites_own_declarations_are_valid() {
        assert_eq!(validate_all(&crate::content_types::declare()), Ok(()));
    }

    #[test]
    fn handles_must_be_snake_case_and_unreserved() {
        for handle in [
            "BlogPost",
            "1post",
            "",
            "sites",
            "agent_conversations",
            "agent_conversation_messages",
            "media",
            "login",
            "logout",
            "users",
            "roles",
            "account",
            "dashboard",
            "settings",
            "mainstay_x",
            "post_locales",
            "post_entries",
            "a_handle_far_too_long_to_name_the_indexes_of_its_tables",
        ] {
            assert!(declare(handle, &[]).validate().is_err(), "{handle} should be refused");
        }
    }

    #[test]
    fn field_names_must_be_camel_case_and_unreserved() {
        for name in ["Slug", "read_time", "", "title", "content", "createdAt", "siteId", "id"] {
            assert!(declare("post", &[name]).validate().is_err(), "{name} should be refused");
        }
    }

    #[test]
    fn a_global_has_no_title_and_shares_its_handles_with_the_entry_types() {
        let banner = ContentType::global("banner", "Banner").fields([Field::text("heading").localized()]);

        assert_eq!(banner.validate(), Ok(()));
        assert_eq!(
            banner.all_fields().map(|field| field.name).collect::<Vec<_>>(),
            ["heading"]
        );
        assert_eq!(
            banner.contract_form(),
            json!({ "handle": "banner", "label": "Banner", "shape": "global", "public": false,
                    "fields": [{ "name": "heading", "type": "text", "required": true, "localized": true }] })
        );
        assert!(validate_all(&[banner, declare("banner", &[])]).is_err());
        assert!(
            ContentType::global("banner", "Banner")
                .fields([Field::text("title")])
                .validate()
                .is_err()
        );
        assert!(
            ContentType::global("banner", "Banner")
                .fields([Field::text("template")])
                .validate()
                .is_err()
        );
    }

    #[test]
    fn a_field_and_a_type_are_declared_once() {
        assert!(declare("post", &["slug", "slug"]).validate().is_err());
        assert!(validate_all(&[declare("post", &[]), declare("post", &[])]).is_err());
    }

    #[test]
    fn a_relation_points_at_declared_entry_types_each_once() {
        let validate = |field| {
            validate_all(&[
                ContentType::new("post", "Post", "posts").fields([field]),
                ContentType::global("banner", "Banner"),
            ])
        };

        assert_eq!(validate(Field::relation("next", &["post"])), Ok(()));
        for field in [
            Field::relation("next", &[]),
            Field::relation("next", &["post", "post"]),
            Field::relation_list("next", &["page"]),
            Field::relation("next", &["banner"]),
            Field::relation("next", &["post"]).default(1),
            Field::relation("next", &["post"]).max(1),
        ] {
            assert!(validate(field).is_err(), "{field:?}");
        }
    }

    #[test]
    fn a_terms_field_names_a_taxonomy_once_and_only_an_entry_holds_one() {
        let tag = || ContentType::taxonomy("tag", "Tag", "tags");
        let validate = |holder: ContentType| validate_all(&[tag(), declare("post", &[]), holder]);
        let page = |fields: Vec<Field>| ContentType::new("page", "Page", "pages").fields(fields);

        assert_eq!(validate(page(vec![Field::terms("tags", "tag")])), Ok(()));
        for fields in [
            vec![Field::terms("tags", "post")],
            vec![Field::terms("tags", "ghost")],
            vec![Field::terms("tags", "tag").localized()],
            vec![Field::terms("tags", "tag").default(1)],
            vec![Field::terms("tags", "tag").max(1)],
            vec![Field::terms("tags", "tag"), Field::terms("more", "tag")],
        ] {
            assert!(validate(page(fields.clone())).is_err(), "{fields:?}");
        }
        assert!(validate(ContentType::global("banner", "Banner").fields([Field::terms("tags", "tag")])).is_err());
        assert_eq!(tag().contract_form()["shape"], "taxonomy");
    }

    #[test]
    fn an_image_needs_sizes_and_a_file_takes_known_extensions() {
        let validate = |field| ContentType::new("post", "Post", "posts").fields([field]).validate();

        assert_eq!(
            validate(Field::image("cover", &[("wide", &[1]), ("cut", &[2, 3])])),
            Ok(())
        );
        assert_eq!(validate(Field::file("paper", &["pdf"])), Ok(()));
        for field in [
            Field::image("cover", &[]),
            Field::image("cover", &[("wide", &[])]),
            Field::image("cover", &[("wide", &[0])]),
            Field::image("cover", &[("wide", &[1, 2, 3])]),
            Field::image("cover", &[("wide@0.5", &[1])]),
            Field::image("cover", &[("wide", &[1]), ("wide", &[2])]),
            Field::image("cover", &[("wide", &[1])]).default(1),
            Field::file("paper", &["html"]),
            Field::file("paper", &[]).max(1),
        ] {
            assert!(validate(field).is_err(), "{field:?}");
        }
    }

    #[test]
    fn a_select_needs_options() {
        let select = ContentType::new("post", "Post", "posts").fields([Field::select("status", &[])]);

        assert!(select.validate().is_err());
    }

    #[test]
    fn a_constraint_must_suit_its_field_and_a_default_must_be_a_value_it_takes() {
        let declare = |field| ContentType::new("post", "Post", "posts").fields([field]);

        for field in [
            Field::text("code").max(0),
            Field::text("code").max(256),
            Field::text("code").min(1),
            Field::integer("count").min(1.5),
            Field::number("score").max(f64::INFINITY),
            Field::boolean("flag").max(1),
            Field::integer("count").min(2).max(1),
            Field::number("score").min(0.5).max(0.25),
            Field::textarea("body").max(10),
            Field::text("code").max(2).default("long"),
            Field::text("code").default(" "),
            Field::integer("count").max(2).default(3),
            Field::integer("count").default(1.5),
            Field::select("status", &["draft"]).default("live"),
        ] {
            assert!(declare(field).validate().is_err(), "{field:?}");
        }
        assert_eq!(declare(Field::number("score").default(1)).validate(), Ok(()));
        assert_eq!(declare(Field::integer("count").min(1).max(1)).validate(), Ok(()));
    }

    #[test]
    fn a_select_option_must_fit_its_column() {
        let select = |length| {
            let option: &'static str = "é".repeat(length).leak();

            ContentType::new("post", "Post", "posts").fields([Field::select("status", vec![option].leak())])
        };

        assert_eq!(select(255).validate(), Ok(()));
        assert!(select(256).validate().is_err());
    }
}
