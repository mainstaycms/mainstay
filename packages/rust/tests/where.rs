use app::content::filter::{LONGEST_WHERE_BYTES, MOST_VALUES};
use laravel::db::{self, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const ARTICLES: &str = "/api/mainstay/entries/article";
const EVERY_ARTICLE: u64 = 27;
const AT_THE_FIRST_MOMENT: u64 = 5;

fn encoded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

async fn filtered(app: &Application, filter: &str) -> TestResponse {
    app.get(format!("{ARTICLES}?where={}", encoded(filter))).await
}

async fn assert_total(app: &Application, filter: &str, total: u64) {
    let response = filtered(app, filter).await;
    response.assert_ok();
    assert_eq!(response.json()["meta"]["total"], total, "where={filter}");
}

#[laravel::test]
async fn a_value_of_another_type_or_form_is_unprocessable(app: Application) -> laravel::Result<()> {
    for filter in [
        r#"{"views":"20"}"#,
        r#"{"views":10.5}"#,
        r#"{"id":true}"#,
        r#"{"id":9223372036854775808}"#,
        r#"{"featured":0}"#,
        r#"{"slug":1}"#,
        r#"{"publishedOn":"2026-3-5"}"#,
        r#"{"publishedOn":"2026-02-30"}"#,
        r#"{"publishedAt":"2026-02-01 08:30:00"}"#,
        r#"{"createdAt":"yesterday"}"#,
        r#"{"rating":1e400}"#,
        r#"{"slug":"a\u0000b"}"#,
        "[]",
    ] {
        filtered(&app, filter)
            .await
            .assert_unprocessable()
            .assert_json_path_where("message", |message: String| !message.is_empty());
    }

    Ok(())
}

#[laravel::test]
async fn where_in_a_shape_that_is_no_string_is_unprocessable(app: Application) -> laravel::Result<()> {
    for query in [
        "where[views]=0",
        "where[]=1",
        "where[]=",
        "where=%7B%22slug%22%3A%22%FF%22%7D",
        "where=%7B%7D&where=%7B%7D",
        &format!("where{}=1", "[a]".repeat(100)),
    ] {
        app.get(format!("{ARTICLES}?{query}")).await.assert_unprocessable();
    }

    Ok(())
}

#[laravel::test]
async fn a_replacement_character_is_an_ordinary_character(app: Application) -> laravel::Result<()> {
    assert_total(&app, "{\"slug\":\"\u{fffd}\"}", 0).await;
    assert_total(&app, "{\"slug\":{\"!=\":\"\u{fffd}\"}}", EVERY_ARTICLE).await;

    Ok(())
}

#[laravel::test]
async fn a_year_below_1000_is_unprocessable(app: Application) -> laravel::Result<()> {
    for filter in [
        r#"{"publishedOn":"0999-12-31"}"#,
        r#"{"createdAt":{">":"0000-01-01T00:00:00+23:00"}}"#,
    ] {
        filtered(&app, filter).await.assert_unprocessable();
    }

    Ok(())
}

#[laravel::test]
async fn the_edges_of_every_column_type_are_answered(app: Application) -> laravel::Result<()> {
    assert_total(&app, r#"{"id":{">":-9223372036854775808}}"#, EVERY_ARTICLE).await;
    assert_total(&app, r#"{"id":{"<":9223372036854775807}}"#, EVERY_ARTICLE).await;
    assert_total(&app, r#"{"views":{"<":9223372036854775807}}"#, EVERY_ARTICLE).await;
    assert_total(&app, r#"{"id":-1}"#, 0).await;
    assert_total(&app, r#"{"rating":{">":1.7976931348623157e308}}"#, 0).await;

    assert_total(
        &app,
        r#"{"createdAt":{">":"1000-01-01T00:00:00+23:59"}}"#,
        EVERY_ARTICLE,
    )
    .await;

    for early in ["1000-01-01", "1969-12-31T23:59:59.5Z"] {
        assert_total(&app, &format!(r#"{{"createdAt":{{">":"{early}"}}}}"#), EVERY_ARTICLE).await;
        assert_total(&app, &format!(r#"{{"createdAt":{{"<":"{early}"}}}}"#), 0).await;
        assert_total(&app, &format!(r#"{{"createdAt":{{"in":["{early}"]}}}}"#), 0).await;
        assert_total(&app, &format!(r#"{{"publishedOn":{{"<":"{early}"}}}}"#), 0).await;
    }
    for late in ["2200-01-01", "9999-12-31", "9999-12-31T23:59:59.9-23:00"] {
        assert_total(&app, &format!(r#"{{"createdAt":{{"<":"{late}"}}}}"#), EVERY_ARTICLE).await;
        assert_total(&app, &format!(r#"{{"createdAt":{{">=":"{late}"}}}}"#), 0).await;
        assert_total(&app, &format!(r#"{{"createdAt":"{late}"}}"#), 0).await;
        assert_total(&app, &format!(r#"{{"publishedOn":{{">":"{late}"}}}}"#), 0).await;
    }

    Ok(())
}

#[laravel::test]
async fn a_fraction_of_a_second_is_compared_not_cut_off(app: Application) -> laravel::Result<()> {
    let at = "2026-02-01T08:30:00";

    assert_total(&app, &format!(r#"{{"publishedAt":"{at}Z"}}"#), AT_THE_FIRST_MOMENT).await;
    for fraction in [".5", ".999999999999", ".0000000001"] {
        assert_total(&app, &format!(r#"{{"publishedAt":"{at}{fraction}Z"}}"#), 0).await;
        assert_total(
            &app,
            &format!(r#"{{"publishedAt":{{">=":"{at}Z","<":"{at}{fraction}Z"}}}}"#),
            AT_THE_FIRST_MOMENT,
        )
        .await;
        assert_total(
            &app,
            &format!(r#"{{"publishedAt":{{"<=":"{at}Z",">=":"{at}{fraction}Z"}}}}"#),
            0,
        )
        .await;
    }

    Ok(())
}

#[laravel::test]
async fn long_lists_and_strings_within_the_limit_are_answered(app: Application) -> laravel::Result<()> {
    let ids = (0..MOST_VALUES).map(|id| id.to_string()).collect::<Vec<_>>().join(",");
    assert_total(&app, &format!(r#"{{"id":{{"in":[{ids}]}}}}"#), EVERY_ARTICLE).await;
    assert_total(&app, &format!(r#"{{"id":{{"not_in":[{ids}]}}}}"#), 0).await;

    let ones = vec!["1"; MOST_VALUES - 1].join(",");
    assert_total(&app, &format!(r#"{{"rating":{{"in":[{ones},null]}}}}"#), {
        let response = filtered(&app, r#"{"rating":{"in":[1,null]}}"#).await;
        response.json()["meta"]["total"].as_u64().expect("a total")
    })
    .await;

    let long = "é".repeat(8000);
    assert_total(&app, &format!(r#"{{"slug":"{long}"}}"#), 0).await;
    assert_total(&app, &format!(r#"{{"body":"{long}"}}"#), 0).await;
    assert_total(&app, r#"{"slug":"' OR 1=1 --"}"#, 0).await;

    let text_of = |bytes: usize| format!(r#"{{"slug":"{}"}}"#, "a".repeat(bytes - r#"{"slug":""}"#.len()));
    assert_total(&app, &format!(" {} ", text_of(LONGEST_WHERE_BYTES)), 0).await;
    filtered(&app, &text_of(LONGEST_WHERE_BYTES + 1))
        .await
        .assert_unprocessable();
    filtered(&app, &format!(r#"{{"id":{{"in":[{ids},1]}}}}"#))
        .await
        .assert_unprocessable();
    filtered(&app, &format!("{}{}", "[".repeat(8000), "]".repeat(8000)))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn a_whole_number_is_compared_exactly_with_a_stored_double(app: Application) -> laravel::Result<()> {
    const OPERATORS: [&str; 8] = ["=", "!=", "<", "<=", ">", ">=", "in", "not_in"];
    const BELOW: [&str; 4] = ["!=", "<", "<=", "not_in"];
    const SAME: [&str; 4] = ["=", "<=", ">=", "in"];
    const ABOVE: [&str; 4] = ["!=", ">", ">=", "not_in"];

    // The stored rating, the operand, and the operators the entry meets.
    for (stored, operand, met) in [
        (9_007_199_254_740_992.0, "9007199254740993", BELOW),
        (9_007_199_254_740_994.0, "9007199254740993", ABOVE),
        (-9_007_199_254_740_992.0, "-9007199254740993", ABOVE),
        (9_223_372_036_854_775_808.0, "9223372036854775807", ABOVE),
        (-9_223_372_036_854_775_808.0, "-9223372036854775808", SAME),
        (-9_223_372_036_854_775_808.0, "-9223372036854775807", BELOW),
        (18_446_744_073_709_551_616.0, "18446744073709551615", ABOVE),
        (9_007_199_254_740_992.0, "9007199254740993.0", SAME),
        (0.30000000000000004_f64, "0.30000000000000004", SAME),
    ] {
        db::table("article")
            .filter(db::col("id").eq(101))
            .update(values! { rating: stored })
            .await?;

        for operator in OPERATORS {
            let operand = match operator {
                "in" | "not_in" => format!("[{operand}]"),
                _ => operand.to_owned(),
            };
            let filter = format!(r#"{{"id":101,"rating":{{"{operator}":{operand}}}}}"#);

            assert_total(&app, &filter, u64::from(met.contains(&operator))).await;
        }
    }

    Ok(())
}
