use laravel::db::{self, values};
use laravel::testing::prelude::*;

const ENTRIES: &str = "/api/mainstay/entries";
const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";

#[laravel::test]
async fn an_entry_is_served_with_every_field(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/blog_post/1"))
        .await
        .assert_ok()
        .assert_json_path("id", 1)
        .assert_json_path("type", "blog_post")
        .assert_json_path("locale", "en")
        .assert_json_path("uri", json!(null))
        .assert_json_path("title", "Hello")
        .assert_json_path("pinned", json!(true));

    Ok(())
}

#[laravel::test]
async fn an_unset_optional_field_is_null(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article/101"))
        .await
        .assert_ok()
        .assert_json_path("blurb", json!(null));

    Ok(())
}

#[laravel::test]
async fn an_entry_of_another_type_is_not_found(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/note/101")).await.assert_not_found();
    app.get(format!("{ENTRIES}/nope/1")).await.assert_status(401);
    app.get(format!("{ENTRIES}/nope/1"))
        .token(ADMIN)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_id_that_is_not_plain_digits_is_not_found(app: Application) -> laravel::Result<()> {
    for id in ["abc", "-1", "1.5", "+1"] {
        app.get(format!("{ENTRIES}/blog_post/{id}")).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn a_listing_is_paginated_by_id_by_default(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article"))
        .await
        .assert_ok()
        .assert_json_count_at("data", 15)
        .assert_json_path("data.0.id", 101)
        .assert_json_path("meta", json!({ "page": 1, "perPage": 15, "total": 27, "lastPage": 2 }));

    Ok(())
}

#[laravel::test]
async fn a_page_past_the_last_is_empty(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article?page=9&perPage=10"))
        .await
        .assert_ok()
        .assert_json_count_at("data", 0)
        .assert_json_path("meta.page", 9)
        .assert_json_path("meta.lastPage", 3);

    Ok(())
}

#[laravel::test]
async fn a_page_too_large_for_a_database_offset_is_empty(app: Application) -> laravel::Result<()> {
    for page in [i64::MAX, i64::MAX / 10] {
        app.get(format!("{ENTRIES}/article?page={page}&perPage=100"))
            .await
            .assert_ok()
            .assert_json_count_at("data", 0)
            .assert_json_path("meta.page", page);
    }

    Ok(())
}

#[laravel::test]
async fn an_empty_type_is_one_empty_page(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/note"))
        .await
        .assert_ok()
        .assert_json_count_at("data", 0)
        .assert_json_path("meta", json!({ "page": 1, "perPage": 15, "total": 0, "lastPage": 1 }));

    Ok(())
}

#[laravel::test]
async fn text_sorts_in_either_direction(app: Application) -> laravel::Result<()> {
    for (sort, slugs) in [
        ("slug", ["gruesse", "hello", "hello-again", "privet"]),
        ("-slug", ["privet", "hello-again", "hello", "gruesse"]),
    ] {
        app.get(format!("{ENTRIES}/blog_post?sort={sort}"))
            .await
            .assert_ok()
            .assert_json_path("data.0.slug", slugs[0])
            .assert_json_path("data.1.slug", slugs[1])
            .assert_json_path("data.2.slug", slugs[2])
            .assert_json_path("data.3.slug", slugs[3]);
    }

    Ok(())
}

#[laravel::test]
async fn equal_text_values_fall_back_to_id(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article?sort=-status"))
        .await
        .assert_ok()
        .assert_json_path("data.0.status", "live")
        .assert_json_path("data.0.id", 102)
        .assert_json_path("data.1.id", 105);

    Ok(())
}

#[laravel::test]
async fn absent_values_sort_last_in_either_direction(app: Application) -> laravel::Result<()> {
    for sort in ["words", "-words"] {
        app.get(format!("{ENTRIES}/blog_post?sort={sort}"))
            .await
            .assert_ok()
            .assert_json_path_where("data", |posts: Vec<serde_json::Value>| {
                let words: Vec<_> = posts.iter().map(|post| post["words"].clone()).collect();
                let first_absent = words.iter().position(|word| word.is_null());
                first_absent.is_none_or(|first| words[first..].iter().all(|word| word.is_null()))
            });
    }

    Ok(())
}

#[laravel::test]
async fn a_malformed_listing_query_is_unprocessable(app: Application) -> laravel::Result<()> {
    for query in [
        "page=0",
        "page=abc",
        "perPage=0",
        "perPage=101",
        "sort=nope",
        "sort=title,-title",
        "sort=-",
    ] {
        app.get(format!("{ENTRIES}/article?{query}"))
            .await
            .assert_unprocessable()
            .assert_json_path_where("message", |message: String| !message.is_empty());
    }

    Ok(())
}

#[laravel::test]
async fn every_kind_of_value_is_served_as_its_json_type(app: Application) -> laravel::Result<()> {
    app.get(format!("{ENTRIES}/article/102"))
        .await
        .assert_ok()
        .assert_json_path("createdAt", "2026-01-01T09:00:00Z")
        .assert_json_path("views", 20)
        .assert_json_path("rating", json!(1.5))
        .assert_json_path("featured", json!(false))
        .assert_json_path("publishedOn", "2026-03-02");
    app.get(format!("{ENTRIES}/article/101"))
        .await
        .assert_ok()
        .assert_json_path("publishedAt", "2026-02-01T08:30:00Z");

    Ok(())
}

#[laravel::test]
async fn a_textarea_value_past_64_kilobytes_is_kept_whole(app: Application) -> laravel::Result<()> {
    let text = "a".repeat(70_000);
    let now = laravel::now().timestamp();

    db::table("note")
        .insert(values! { id: 9000, created_at: now, updated_at: now })
        .await?;
    db::table("note_locales")
        .insert(values! { parent_id: 9000, locale: "en", title: "Long", text: text.clone() })
        .await?;

    app.get(format!("{ENTRIES}/note/9000"))
        .await
        .assert_ok()
        .assert_json_path("text", text);

    Ok(())
}
