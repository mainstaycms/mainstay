//! Creates the tables and columns the declarations ask for. Nothing is ever dropped or retyped: a
//! column that doesn't match its declaration stops the sync before anything changes.

use laravel::db::schema::{Column as LiveColumn, Schema};
use laravel::db::{self, AnyConnection, AnyTransaction, Driver};

use super::content_type::ContentType;
use super::table::{Column, ColumnKind, SITE_COLUMN, Table};

/// An entry holds a term once; also the way to an entry's terms.
const TERM_ENTRY_KEY: [&str; 3] = ["entry_type", "entry_id", "term_id"];

enum Change<'a> {
    CreateTable(&'a ContentType, Table),
    CreateTermEntries(&'a ContentType, Table),
    AddColumn(String, Column),
}

/// What the changes run on: one transaction where the database can roll them back.
enum Target<'a, 'transaction> {
    Connection(&'a AnyConnection),
    Transaction(&'a mut AnyTransaction<'transaction>),
}

impl Target<'_, '_> {
    fn schema(&mut self) -> Schema<'_> {
        match self {
            Self::Connection(connection) => connection.schema(),
            Self::Transaction(transaction) => transaction.schema(),
        }
    }
}

#[derive(Default)]
struct Plan<'a> {
    changes: Vec<Change<'a>>,
    mismatches: Vec<String>,
}

/// Returns a line for each table or column created, none when the database is already in step.
///
/// # Errors
///
/// Returns an error naming every mismatch, with the database untouched, or when a query fails. A
/// failed query rolls every change back, except on MySQL and MariaDB, which commit each one.
pub async fn sync(types: &[ContentType]) -> laravel::Result<Vec<String>> {
    let connection = db::default_connection()?;
    let mut plan = Plan::default();

    for content_type in types {
        let [main, locales] = content_type.tables();

        plan_table(&connection, content_type, &main, &locales, &mut plan).await?;
        plan_table(&connection, content_type, &locales, &main, &mut plan).await?;

        if content_type.is_taxonomy() {
            plan_term_entries(&connection, content_type, &mut plan).await?;
        }
    }

    if !plan.mismatches.is_empty() {
        return Err(laravel::Error::msg(format!(
            "the database does not match the declared types, so nothing was changed:\n{}",
            plan.mismatches.join("\n")
        )));
    }

    // MySQL and MariaDB commit at each schema statement, which would end a transaction under us...
    if matches!(connection.driver(), Driver::MySql | Driver::MariaDb) {
        return apply_all(Target::Connection(&connection), plan.changes).await;
    }

    connection
        .transaction(async |transaction| apply_all(Target::Transaction(transaction), plan.changes).await)
        .await
}

async fn apply_all(mut target: Target<'_, '_>, changes: Vec<Change<'_>>) -> laravel::Result<Vec<String>> {
    let mut done = Vec::new();

    for change in changes {
        done.push(apply(&mut target, change).await?);
    }

    Ok(done)
}

async fn plan_table<'a>(
    connection: &AnyConnection,
    content_type: &'a ContentType,
    table: &Table,
    sibling: &Table,
    plan: &mut Plan<'a>,
) -> laravel::Result<()> {
    let name = &table.name;

    if !connection.schema().has_table(name.as_str()).await? {
        plan.changes.push(Change::CreateTable(content_type, table.clone()));
        return Ok(());
    }

    let live = connection.schema().columns(name.as_str()).await?;
    let sibling_live = if connection.schema().has_table(sibling.name.as_str()).await? {
        connection.schema().columns(sibling.name.as_str()).await?
    } else {
        Vec::new()
    };
    let holds_rows = db::table(name.as_str()).count().await? > 0;

    for column in &table.columns {
        let qualified = format!("{name}.{}", column.name);

        match live.iter().find(|live| live.name == column.name) {
            Some(live) => plan
                .mismatches
                .extend(mismatch(connection.driver(), &qualified, column, live)),
            None if !column.is_content() => plan
                .mismatches
                .push(format!("{qualified}: missing, and the table can't be given it")),
            // Adding it empty beside the old values would hide them, as when a field turns localized...
            None if sibling_live.iter().any(|live| live.name == column.name) => plan
                .mismatches
                .push(format!("{qualified}: missing, but {} has that column", sibling.name)),
            None if !column.is_nullable && holds_rows => plan.mismatches.push(format!(
                "{qualified}: required, and the rows already in the table have no value for it"
            )),
            None => plan.changes.push(Change::AddColumn(name.clone(), column.clone())),
        }
    }

    if *name == content_type.locales_table() {
        plan_locales_constraints(connection, content_type, plan).await?;
    } else if content_type.is_global() {
        plan_global_constraint(connection, content_type, plan).await?;
    }

    Ok(())
}

fn mismatch(driver: Driver, qualified: &str, column: &Column, live: &LiveColumn) -> Option<String> {
    (!matches(driver, column, live)).then(|| {
        format!(
            "{qualified}: {}{} in the database, declared {}{}",
            live.type_name,
            nullability(live.nullable),
            type_name(driver, column.kind),
            nullability(column.is_nullable),
        )
    })
}

/// A taxonomy's table of the entries holding its terms, made whole or left as it is.
async fn plan_term_entries<'a>(
    connection: &AnyConnection,
    taxonomy: &'a ContentType,
    plan: &mut Plan<'a>,
) -> laravel::Result<()> {
    let table = taxonomy.term_entries_table();
    let name = table.name.as_str();

    if !connection.schema().has_table(name).await? {
        plan.changes.push(Change::CreateTermEntries(taxonomy, table.clone()));
        return Ok(());
    }

    let live = connection.schema().columns(name).await?;

    for column in &table.columns {
        let qualified = format!("{name}.{}", column.name);

        match live.iter().find(|live| live.name == column.name) {
            Some(live) => plan
                .mismatches
                .extend(mismatch(connection.driver(), &qualified, column, live)),
            None => plan
                .mismatches
                .push(format!("{qualified}: missing, and the table can't be given it")),
        }
    }

    if !connection.schema().has_unique(name, TERM_ENTRY_KEY).await? {
        plan.mismatches
            .push(format!("{name}: no unique index on (entry_type, entry_id, term_id)"));
    }

    Ok(())
}

/// What holds a global to one record is only given as its table is created.
async fn plan_global_constraint(
    connection: &AnyConnection,
    content_type: &ContentType,
    plan: &mut Plan<'_>,
) -> laravel::Result<()> {
    let name = content_type.main_table();

    if !connection.schema().has_unique(name.as_str(), [SITE_COLUMN]).await? {
        plan.mismatches
            .push(format!("{name}: no unique index on ({SITE_COLUMN})"));
    }

    Ok(())
}

/// A locales table is only given its constraints as it is created, so one lacking either is refused.
async fn plan_locales_constraints(
    connection: &AnyConnection,
    content_type: &ContentType,
    plan: &mut Plan<'_>,
) -> laravel::Result<()> {
    let name = content_type.locales_table();
    let main = content_type.main_table();

    if !connection
        .schema()
        .has_unique(name.as_str(), ["parent_id", "locale"])
        .await?
    {
        plan.mismatches
            .push(format!("{name}: no unique index on (parent_id, locale)"));
    }

    let has_foreign_key = connection
        .schema()
        .foreign_keys(name.as_str())
        .await?
        .iter()
        .any(|key| key.columns == ["parent_id"] && key.foreign_table == main && key.foreign_columns == ["id"]);

    if !has_foreign_key {
        plan.mismatches
            .push(format!("{name}: no foreign key from parent_id to {main}.id"));
    }

    Ok(())
}

async fn apply(target: &mut Target<'_, '_>, change: Change<'_>) -> laravel::Result<String> {
    match change {
        Change::CreateTable(content_type, table) => {
            let is_locales = table.name == content_type.locales_table();
            let is_global_record = content_type.is_global() && !is_locales;

            target
                .schema()
                .create(table.name.as_str(), |blueprint| {
                    for column in &table.columns {
                        column.define(blueprint, column.is_nullable, false);
                    }

                    if is_global_record {
                        blueprint
                            .unique([SITE_COLUMN])
                            .name(format!("{}_site_unique", content_type.handle));
                    }

                    if is_locales {
                        let handle = content_type.handle;

                        blueprint
                            .foreign("parent_id")
                            .references(content_type.main_table(), "id")
                            .name(format!("{handle}_parent_foreign"));
                        blueprint
                            .unique(["parent_id", "locale"])
                            .name(format!("{handle}_locale_unique"));
                    }
                })
                .await?;

            Ok(format!("created table {}", table.name))
        }
        Change::CreateTermEntries(taxonomy, table) => {
            target
                .schema()
                .create(table.name.as_str(), |blueprint| {
                    for column in &table.columns {
                        column.define(blueprint, column.is_nullable, false);
                    }

                    let handle = taxonomy.handle;

                    blueprint
                        .unique(TERM_ENTRY_KEY)
                        .name(format!("{handle}_entries_unique"));
                    // `where` looks an entry up by its term.
                    blueprint
                        .index(["term_id", "entry_type"])
                        .name(format!("{handle}_term_index"));
                })
                .await?;

            Ok(format!("created table {}", table.name))
        }
        Change::AddColumn(table, column) => {
            // SQLite refuses to add a NOT NULL column without a default, even to an empty table...
            target
                .schema()
                .alter(table.as_str(), |blueprint| column.define(blueprint, true, false))
                .await?;

            if !column.is_nullable {
                target
                    .schema()
                    .alter(table.as_str(), |blueprint| column.define(blueprint, false, true))
                    .await?;
            }

            Ok(format!("added column {table}.{}", column.name))
        }
    }
}

fn matches(driver: Driver, column: &Column, live: &LiveColumn) -> bool {
    // The fraction digits of a time column follow `DB_TIME_PRECISION`, not the declaration...
    let live_type = match column.kind {
        ColumnKind::Timestamp => without_precision(&live.type_name),
        _ => live.type_name.to_lowercase(),
    };

    live_type == type_name(driver, column.kind) && live.nullable == column.is_nullable
}

fn without_precision(type_name: &str) -> String {
    let lowercase = type_name.to_lowercase();

    match (lowercase.find('('), lowercase.find(')')) {
        (Some(open), Some(close)) => format!("{}{}", &lowercase[..open], &lowercase[close + 1..]),
        _ => lowercase,
    }
}

/// The type each database reports for a column the schema builder made of this kind.
fn type_name(driver: Driver, kind: ColumnKind) -> &'static str {
    use ColumnKind as Kind;

    match driver {
        Driver::Postgres => match kind {
            Kind::Id | Kind::ParentId | Kind::AccountId | Kind::BigInteger => "bigint",
            Kind::String => "character varying(255)",
            Kind::Text => "text",
            Kind::Double => "double precision",
            Kind::Boolean => "boolean",
            Kind::Date => "date",
            Kind::Timestamp => "timestamp without time zone",
        },
        Driver::MySql | Driver::MariaDb => match kind {
            Kind::Id | Kind::ParentId | Kind::AccountId => "bigint unsigned",
            Kind::BigInteger => "bigint",
            Kind::String => "varchar(255)",
            Kind::Text => "longtext",
            Kind::Double => "double",
            Kind::Boolean => "tinyint(1)",
            Kind::Date => "date",
            Kind::Timestamp => "datetime",
        },
        Driver::Sqlite => match kind {
            Kind::Id | Kind::ParentId | Kind::AccountId | Kind::BigInteger => "integer",
            Kind::String => "varchar",
            Kind::Text => "text",
            Kind::Double => "double",
            Kind::Boolean => "tinyint(1)",
            Kind::Date => "date",
            Kind::Timestamp => "datetime",
        },
    }
}

fn nullability(is_nullable: bool) -> &'static str {
    if is_nullable { ", nullable" } else { ", not null" }
}
