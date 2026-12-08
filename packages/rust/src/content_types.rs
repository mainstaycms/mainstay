//! The content types this site serves. A real site replaces this file with its own, then runs
//! `mainstay:sync`. These four are the contract's fixtures (`contract/fixtures/seed.json`).

use crate::content::content_type::ContentType;
use crate::content::field::Field;

pub fn declare() -> Vec<ContentType> {
    vec![
        ContentType::new("article", "Article", "articles").public().fields([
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
        ContentType::new("blog_post", "Blog Post", "blog_posts")
            .public()
            .fields([
                Field::text("slug"),
                Field::integer("words").optional(),
                Field::boolean("pinned"),
                Field::textarea("editorNote").optional().localized().internal(),
                Field::integer("budget").internal(),
            ]),
        ContentType::new("note", "Note", "notes")
            .public()
            .fields([Field::textarea("text").optional().localized()]),
        ContentType::new("memo", "Memo", "memos").fields([
            Field::textarea("body").optional().localized(),
            Field::select("audience", &["staff", "board"]),
            Field::text("secretCode").optional().internal(),
        ]),
    ]
}
