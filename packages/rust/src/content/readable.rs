use serde_json::{Value, json};

use super::content_type::{ContentType, Shape};
use super::field::Field;

/// Which types a caller may read at all, which decides what a reference to several of them names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Audience {
    /// Only the public types.
    Nobody,
    /// Every type.
    Token,
}

impl Audience {
    pub fn reads(self, content_type: &ContentType) -> bool {
        self == Self::Token || content_type.is_public
    }
}

/// A content type as one caller reads it. Payloads, descriptions, queries and sorting all take
/// their fields from here, so a field the caller may not see is in none of them.
#[derive(Clone, Copy, Debug)]
pub struct Readable<'a> {
    pub content_type: &'a ContentType,
    shows_internal: bool,
    audience: Audience,
}

impl<'a> Readable<'a> {
    /// Only [`crate::access`] decides who reads what, so only the app itself builds one. This one is
    /// as a token reads: every type is readable.
    pub(crate) fn new(content_type: &'a ContentType, shows_internal: bool) -> Self {
        Self {
            content_type,
            shows_internal,
            audience: Audience::Token,
        }
    }

    /// A public type as nobody reads it.
    pub(crate) fn for_nobody(content_type: &'a ContentType) -> Self {
        Self {
            content_type,
            shows_internal: false,
            audience: Audience::Nobody,
        }
    }

    pub fn audience(self) -> Audience {
        self.audience
    }

    /// Whether the caller sees every field, the internal ones included.
    pub fn shows_internal(self) -> bool {
        self.shows_internal
    }

    /// `title` and `content` first, then the declared fields the caller may see, the order of every payload.
    pub fn fields(self) -> impl Iterator<Item = Field> + use<'a> {
        self.content_type
            .all_fields()
            .filter(move |field| self.shows_internal || !field.is_internal)
    }

    pub fn description(self) -> Value {
        let (properties, names): (serde_json::Map<String, Value>, Vec<&str>) = self
            .fields()
            .map(|field| ((field.name.to_owned(), field.input_schema(self.audience)), field.name))
            .unzip();

        json!({
            "handle": self.content_type.handle,
            "label": self.content_type.label,
            "shape": match self.content_type.shape {
                Shape::Entry => "entry",
                Shape::Global => "global",
                Shape::Taxonomy => "taxonomy",
            },
            "routed": self.content_type.route.is_some(),
            "public": self.content_type.is_public,
            "input": {
                "type": "object",
                "title": studly_case(self.content_type.handle),
                "properties": properties,
                "required": names,
                "additionalProperties": false,
            },
        })
    }
}

pub(super) fn studly_case(handle: &str) -> String {
    handle
        .split('_')
        .filter_map(|word| {
            let mut letters = word.chars();
            let first = letters.next()?;
            Some(first.to_uppercase().chain(letters).collect::<String>())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blog_post() -> ContentType {
        ContentType::new("blog_post", "Blog Post", "blog_posts")
            .fields([Field::text("slug").optional(), Field::integer("budget").internal()])
    }

    #[test]
    fn the_description_titles_the_input_in_studly_case_and_requires_every_property() {
        let description = Readable::new(&blog_post(), true).description();

        assert_eq!(description["input"]["title"], "BlogPost");
        assert_eq!(
            description["input"]["required"],
            json!(["title", "content", "slug", "budget"])
        );
        assert_eq!(
            description["input"]["properties"]["slug"],
            json!({ "type": ["string", "null"], "maxLength": 255 })
        );
    }

    #[test]
    fn an_internal_field_is_left_out_unless_shown() {
        let description = Readable::new(&blog_post(), false).description();

        assert_eq!(description["input"]["required"], json!(["title", "content", "slug"]));
        assert_eq!(description["input"]["properties"].get("budget"), None);
    }
}
