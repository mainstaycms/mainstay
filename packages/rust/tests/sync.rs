use app::content::content_type::ContentType;
use app::content::field::Field;
use app::content::sync::sync;
use laravel::db::{self, Driver, values};
use laravel::testing::prelude::*;

/// MySQL commits DDL at once, past the test's rollback, so each test starts by clearing its own
/// tables.
async fn forget(handle: &str) -> laravel::Result<()> {
    let connection = db::default_connection()?;

    for table in [
        format!("{handle}_entries"),
        format!("{handle}_locales"),
        handle.to_owned(),
    ] {
        connection.schema().drop_if_exists(table.as_str()).await?;
    }

    Ok(())
}

fn probe(handle: &'static str, fields: impl IntoIterator<Item = Field>) -> ContentType {
    ContentType::new(handle, "Probe", "probes").fields(fields)
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    db::default_connection()?.schema().has_column(table, column).await
}

async fn refusal(types: &[ContentType]) -> String {
    sync(types).await.expect_err("the sync is refused").to_string()
}

async fn insert_row(handle: &str) -> laravel::Result<()> {
    db::table(handle)
        .insert(values! {
            created_at: laravel::now().timestamp(),
            updated_at: laravel::now().timestamp(),
        })
        .await?;

    Ok(())
}

/// Every kind of column, so each database's name for it is checked against what sync expects.
fn every_kind() -> [Field; 8] {
    [
        Field::text("short"),
        Field::textarea("long").optional(),
        Field::integer("whole"),
        Field::number("fraction").optional(),
        Field::boolean("flag"),
        Field::date("day").optional(),
        Field::moment("instant"),
        Field::select("choice", &["one"]).localized(),
    ]
}

#[laravel::test]
async fn missing_tables_and_columns_are_created_once(_app: Application) -> laravel::Result<()> {
    forget("probe_grown").await?;

    let first = sync(&[probe("probe_grown", [])]).await?;
    assert_eq!(
        first,
        ["created table probe_grown", "created table probe_grown_locales"]
    );

    let grown = [probe("probe_grown", every_kind())];
    assert_eq!(sync(&grown).await?.len(), every_kind().len());
    assert!(has_column("probe_grown", "whole").await?);
    assert!(has_column("probe_grown_locales", "choice").await?);

    assert_eq!(sync(&grown).await?, Vec::<String>::new());
    // SQLite rebuilds a table to make a column required, which must not lose the sibling's key...
    let keys = db::default_connection()?
        .schema()
        .foreign_keys("probe_grown_locales")
        .await?;
    assert_eq!(keys.len(), 1);

    Ok(())
}

#[laravel::test]
async fn a_mismatched_column_stops_the_sync_before_anything_changes(_app: Application) -> laravel::Result<()> {
    forget("probe_retyped").await?;
    forget("probe_new").await?;
    sync(&[probe(
        "probe_retyped",
        [Field::text("size"), Field::text("note").optional()],
    )])
    .await?;

    let message = refusal(&[
        probe("probe_new", []),
        probe(
            "probe_retyped",
            [
                Field::integer("size"),
                Field::text("note"),
                Field::text("added").optional(),
            ],
        ),
    ])
    .await;

    assert!(message.contains("probe_retyped.size"), "{message}");
    assert!(message.contains("probe_retyped.note"), "{message}");
    assert!(!has_column("probe_retyped", "added").await?);
    assert!(!db::default_connection()?.schema().has_table("probe_new").await?);

    Ok(())
}

#[laravel::test]
async fn a_required_column_is_not_added_beside_existing_rows(_app: Application) -> laravel::Result<()> {
    forget("probe_filled").await?;
    sync(&[probe("probe_filled", [])]).await?;
    insert_row("probe_filled").await?;

    let message = refusal(&[probe("probe_filled", [Field::integer("views")])]).await;

    assert!(message.contains("probe_filled.views"), "{message}");
    assert!(!has_column("probe_filled", "views").await?);

    Ok(())
}

#[laravel::test]
async fn a_field_turned_localized_is_not_given_an_empty_second_column(_app: Application) -> laravel::Result<()> {
    forget("probe_moved").await?;
    sync(&[probe("probe_moved", [Field::text("summary").optional()])]).await?;

    let message = refusal(&[probe("probe_moved", [Field::text("summary").optional().localized()])]).await;

    assert!(message.contains("probe_moved_locales.summary"), "{message}");
    assert!(!has_column("probe_moved_locales", "summary").await?);

    Ok(())
}

/// Replaces the locales table of a type without fields by one holding only the constraints asked for.
async fn recreate_locales(handle: &str, has_unique: bool, has_foreign_key: bool) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    let table = format!("{handle}_locales");

    connection.schema().drop_if_exists(table.as_str()).await?;
    connection
        .schema()
        .create(table.as_str(), |blueprint| {
            blueprint.id();
            blueprint.foreign_id("parent_id");
            blueprint.string("locale");
            blueprint.string("title");

            if has_unique {
                blueprint.unique(["parent_id", "locale"]);
            }

            if has_foreign_key {
                blueprint.foreign("parent_id").references(handle, "id");
            }
        })
        .await?;

    Ok(())
}

#[laravel::test]
async fn a_locales_table_without_its_unique_index_is_refused(_app: Application) -> laravel::Result<()> {
    forget("probe_repeatable").await?;
    sync(&[probe("probe_repeatable", [])]).await?;
    recreate_locales("probe_repeatable", false, true).await?;

    let message = refusal(&[probe("probe_repeatable", [])]).await;

    assert!(message.contains("no unique index"), "{message}");

    Ok(())
}

#[laravel::test]
async fn a_locales_table_without_its_foreign_key_is_refused(_app: Application) -> laravel::Result<()> {
    forget("probe_orphaned").await?;
    sync(&[probe("probe_orphaned", [])]).await?;
    recreate_locales("probe_orphaned", true, false).await?;

    let message = refusal(&[probe("probe_orphaned", [])]).await;

    assert!(message.contains("no foreign key"), "{message}");

    Ok(())
}

#[laravel::test]
async fn a_sync_that_fails_part_way_changes_nothing(_app: Application) -> laravel::Result<()> {
    let connection = db::default_connection()?;

    // MySQL and MariaDB commit each schema statement, so there is nothing to roll back...
    if matches!(connection.driver(), Driver::MySql | Driver::MariaDb) {
        return Ok(());
    }

    forget("probe_first").await?;
    forget("probe_second").await?;
    // An index name is taken once per database, so creating probe_second_locales fails...
    connection.schema().drop_if_exists("probe_blocker").await?;
    connection
        .schema()
        .create("probe_blocker", |blueprint| {
            blueprint.integer("number");
            blueprint.unique(["number"]).name("probe_second_locale_unique");
        })
        .await?;
    let types = [probe("probe_first", []), probe("probe_second", [])];

    let message = refusal(&types).await;
    assert!(message.contains("probe_second_locale_unique"), "{message}");

    for table in ["probe_first", "probe_first_locales", "probe_second"] {
        assert!(!connection.schema().has_table(table).await?, "{table} was left behind");
    }

    connection.schema().drop_if_exists("probe_blocker").await?;
    assert_eq!(sync(&types).await?.len(), 4);

    Ok(())
}

#[laravel::test]
async fn a_column_no_longer_declared_is_kept(_app: Application) -> laravel::Result<()> {
    forget("probe_shrunk").await?;
    sync(&[probe("probe_shrunk", [Field::text("old").optional()])]).await?;

    assert_eq!(sync(&[probe("probe_shrunk", [])]).await?, Vec::<String>::new());
    assert!(has_column("probe_shrunk", "old").await?);

    Ok(())
}

#[laravel::test]
async fn a_table_made_before_owners_and_the_trash_is_given_both_columns(_app: Application) -> laravel::Result<()> {
    forget("probe_older").await?;
    sync(&[probe("probe_older", [])]).await?;
    insert_row("probe_older").await?;
    let connection = db::default_connection()?;

    for column in ["owner_id", "deleted_at"] {
        connection
            .schema()
            .alter("probe_older", |table| {
                table.drop_column(column);
            })
            .await?;
    }

    assert_eq!(
        sync(&[probe("probe_older", [])]).await?,
        [
            "added column probe_older.owner_id",
            "added column probe_older.deleted_at"
        ]
    );
    assert!(sync(&[probe("probe_older", [])]).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_taxonomy_is_given_its_table_of_holders_once(_app: Application) -> laravel::Result<()> {
    forget("probe_terms").await?;
    let taxonomy = [ContentType::taxonomy("probe_terms", "Probe", "probes")];

    let first = sync(&taxonomy).await?;

    assert_eq!(
        first,
        [
            "created table probe_terms",
            "created table probe_terms_locales",
            "created table probe_terms_entries"
        ]
    );
    assert_eq!(sync(&taxonomy).await?, Vec::<String>::new());

    // A table of that name made another way is refused, not written to.
    let connection = db::default_connection()?;
    connection.schema().drop_if_exists("probe_terms_entries").await?;
    connection
        .schema()
        .create("probe_terms_entries", |table| {
            table.string("term_id");
        })
        .await?;
    let refused = refusal(&taxonomy).await;
    assert!(refused.contains("probe_terms_entries.term_id"), "{refused}");
    assert!(refused.contains("probe_terms_entries.position: missing"), "{refused}");
    forget("probe_terms").await?;

    Ok(())
}
