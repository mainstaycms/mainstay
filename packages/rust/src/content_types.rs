//! The content types this site serves. A real site replaces this file with its own, then runs
//! `mainstay:sync`. These types and blocks are the contract's fixtures (`contract/fixtures/seed.json`).

use crate::content::blocks::Block;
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
        ContentType::new("sample", "Sample", "samples").public().fields([
            Field::text("code").max(8),
            Field::text("caption").optional().localized(),
            Field::textarea("notes").optional().localized(),
            Field::text("motto").optional().localized().default("hello"),
            Field::integer("quantity").min(1).max(10),
            Field::integer("rank").optional(),
            Field::number("score").optional().min(-1.5).max(99.5),
            Field::number("weight").default(1.5),
            Field::boolean("active"),
            Field::boolean("checked").optional(),
            Field::date("day").optional().localized(),
            Field::moment("at").optional(),
            Field::select("size", &["s", "m", "l"]).default("m"),
            Field::select("tone", &["warm", "cool"]).optional().default("warm"),
            Field::text("secret").optional().internal(),
            Field::integer("tier").internal().default(3),
        ]),
        ContentType::new("scrap", "Scrap", "scraps").fields([Field::textarea("text").optional().localized()]),
        // A global is declared beside the entry types; its capabilities are named by its handle.
        ContentType::global("banner", "Banner").public().fields([
            Field::text("heading").localized(),
            Field::text("code").max(8),
            Field::text("caption").optional().localized(),
            Field::textarea("notes").optional().localized(),
            Field::text("motto").optional().localized().default("hello"),
            Field::integer("quantity").min(1).max(10),
            Field::integer("rank").optional(),
            Field::number("score").optional().min(-1.5).max(99.5),
            Field::number("weight").default(1.5),
            Field::boolean("active"),
            Field::boolean("checked").optional(),
            Field::date("day").optional().localized(),
            Field::moment("at").optional(),
            Field::select("size", &["s", "m", "l"]).default("m"),
            Field::select("tone", &["warm", "cool"]).optional().default("warm"),
            Field::text("secret").optional().internal(),
            Field::integer("tier").internal().default(3),
        ]),
        ContentType::global("vault", "Vault").fields([
            Field::textarea("text").optional().localized(),
            Field::text("secret").optional().internal(),
        ]),
        ContentType::new("person", "Person", "people").public().fields([
            Field::textarea("bio").optional().localized(),
            Field::integer("rate").internal(),
            Field::relation("mentor", &["person"]).optional(),
        ]),
        ContentType::new("dossier", "Dossier", "dossiers")
            .fields([Field::text("code"), Field::text("secret").optional().internal()]),
        ContentType::new("story", "Story", "stories").public().fields([
            Field::relation("author", &["person"]).optional(),
            Field::relation_list("editors", &["person"]).optional(),
            Field::relation("file", &["dossier"]).optional(),
            Field::relation_list("refs", &["person", "story"]).optional(),
        ]),
        ContentType::new("link", "Link", "links").public().fields([
            Field::relation("lead", &["sample"]),
            Field::relation("either", &["sample", "scrap"]).optional(),
            Field::relation_list("many", &["sample"]).optional(),
            Field::relation_list("mixed", &["sample", "scrap"]).optional(),
        ]),
        ContentType::global("board", "Board").public().fields([
            Field::relation("lead", &["sample"]).optional().localized(),
            Field::relation_list("picks", &["sample", "scrap"]),
        ]),
        // A taxonomy's entries are terms, which a terms field holds.
        ContentType::taxonomy("tag", "Tag", "tags").public().fields([
            Field::text("slug").optional().localized(),
            Field::text("note").optional().internal(),
        ]),
        ContentType::taxonomy("topic", "Topic", "topics"),
        ContentType::taxonomy("label", "Label", "labels").public(),
        ContentType::new("guide", "Guide", "guides").public().fields([
            Field::terms("tags", "tag").optional(),
            Field::terms("topics", "topic").optional(),
        ]),
        ContentType::new("card", "Card", "cards")
            .public()
            .fields([Field::terms("tags", "tag").optional(), Field::terms("labels", "label")]),
        ContentType::new("essay", "Essay", "essays")
            .public()
            .fields([Field::rich_text("lede")]),
        ContentType::global("notice", "Notice")
            .public()
            .fields([Field::rich_text("body").optional().localized()]),
        ContentType::global("ticker", "Ticker").public().fields([
            Field::text("headline").localized(),
            Field::text("code").optional(),
            Field::text("secret").optional().internal(),
        ]),
        // A route gives each entry a path in every locale it is written in.
        ContentType::new("page", "Page", "pages")
            .public()
            .route_per_locale(&[("en", "/{section}/{slug}"), ("nl", "/{section}/pagina/{slug}")])
            .fields([
                Field::text("section"),
                Field::text("slug").localized(),
                Field::relation("parent", &["page"]).optional(),
            ]),
        ContentType::new("brief", "Brief", "briefs").route("/news/about"),
        // Images and files are ids of items of the media library.
        ContentType::new("album", "Album", "albums").public().fields([
            Field::image(
                "cover",
                &[("square", &[120, 120]), ("wide", &[300]), ("huge", &[1200, 400])],
            )
            .optional(),
            Field::image("backdrop", &[("thumb", &[160, 90])])
                .optional()
                .localized(),
            Field::file("leaflet", &[]).optional(),
            Field::image("proof", &[("thumb", &[160, 90])]).optional().internal(),
        ]),
        ContentType::new("gallery", "Gallery", "galleries").public().fields([
            Field::image("photo", &[("thumb", &[160, 90])]),
            Field::image("snap", &[("thumb", &[160, 90])]).optional().localized(),
            Field::file("paper", &["pdf"]).optional(),
            Field::file("attachment", &[]).optional(),
            Field::relation("album", &["album"]).optional(),
        ]),
        ContentType::global("emblem", "Emblem").public().fields([
            Field::image("logo", &[("thumb", &[160, 90])]).optional(),
            Field::file("sheet", &[]).optional(),
        ]),
        // These two name blocks, which their content holds among its text.
        ContentType::new("landing", "Landing", "landings")
            .public()
            .route("/landing/{slug}")
            .blocks(&["hero", "grid", "column", "figure", "callout"])
            .fields([Field::text("slug").localized()]),
        ContentType::new("showcase", "Showcase", "showcases")
            .public()
            .as_page("Showcases")
            .blocks(&["hero", "grid", "column", "figure", "callout"]),
        // Only the MCP tests of the contract write it.
        ContentType::global("slogan", "Slogan")
            .public()
            .fields([Field::text("line").localized()]),
    ]
}

/// The site blocks, which a type or another block holds by handle.
pub fn declare_blocks() -> Vec<Block> {
    vec![
        Block::new("hero").fields([
            Field::text("headline").max(40),
            Field::textarea("intro").optional(),
            Field::select("tone", &["light", "dark"]).default("light"),
            Field::boolean("wide").default(false),
        ]),
        Block::new("tile").fields([
            Field::text("title"),
            Field::integer("span").min(1).max(4).default(1),
            Field::number("weight").optional().min(0).max(10),
            Field::date("day").optional(),
            Field::moment("at").optional(),
            Field::relation("person", &["person"]).optional(),
            Field::relation_list("refs", &["person", "dossier"]).optional(),
            Field::relation("sample", &["sample"]).optional(),
        ]),
        Block::new("figure").fields([
            Field::image("photo", &[("strip", &[200, 50])]),
            Field::text("caption").optional(),
            Field::file("attachment", &["pdf"]).optional(),
        ]),
        Block::new("callout").fields([Field::rich_text("body").optional()]),
        Block::new("grid")
            .fields([Field::integer("columns").min(1).max(6).default(3)])
            .blocks(&["tile"]),
        Block::new("column")
            .blocks(&["tile", "figure", "callout", "column"])
            .text(),
    ]
}
