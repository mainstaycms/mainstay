//! The content types this site serves. A real site replaces this file with its own, then runs
//! `mainstay:sync`. These three are the contract's fixtures (`contract/fixtures/seed.json`).

use crate::content::content_type::ContentType;
use crate::content::field::Field;

pub fn declare() -> Vec<ContentType> {
    vec![
        ContentType::new("article", "Article").fields([
            Field::text("slug").localized(),
            Field::text("blurb").optional().localized(),
            Field::textarea("body").optional().localized(),
            Field::integer("views"),
            Field::number("rating").optional(),
            Field::boolean("featured"),
            Field::boolean("reviewed").optional(),
            Field::date("publishedOn").optional().localized(),
            Field::moment("publishedAt").optional(),
            Field::select("status", &["draft", "live", "archived"]),
        ]),
        ContentType::new("blog_post", "Blog Post").fields([
            Field::text("slug"),
            Field::integer("words").optional(),
            Field::boolean("pinned"),
        ]),
        ContentType::new("note", "Note").fields([Field::textarea("text").optional().localized()]),
    ]
}
