use laravel::db::{self, AnyRow, Builder, Condition, Order, Values, col, expr};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use super::blocks;
use super::change::Change;
use super::content_type::ContentType;
use super::document;
use super::field::{CONTENT_FIELD_NAME, Field, FieldKind};
use super::filter::{Comparison, Filter, Test};
use super::listing::{Pagination, SortKey};
use super::owner::Owner;
use super::paths::{self, Build, PATHS_TABLE};
use super::readable::Readable;
use super::refusal::Refusal;
use super::seed::column_value;
use super::table::{OWNER_COLUMN, TRASHED_COLUMN, column_name};
use super::targets;
use super::terms;
use super::unique_json;

/// How often a write is run again where the database cancels it for a deadlock or a lock it could
/// not wait for. SQLite takes one writer at a time and waits five seconds for its turn, which long
/// lists written side by side outlast: this waits a minute. A write that lost a first-write race on
/// a global on MySQL is run again too.
// ponytail: a write queued longer is a 500; a queue in the app if that is reached.
pub(super) const WRITE_ATTEMPTS: u32 = 12;
/// How many ids one query binds, within the parameters every database takes in a statement.
pub(super) const IDS_PER_QUERY: usize = 10_000;

pub struct Entry {
    pub id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Its path in the locale read, where its type has a route.
    pub uri: Option<String>,
    /// Every field the caller may see by name, null where nothing is stored.
    pub fields: Map<String, Value>,
}

pub struct EntryPage {
    pub entries: Vec<Entry>,
    pub total: u64,
}

pub async fn page_of(
    readable: Readable<'_>,
    locale: &str,
    filters: &[Filter],
    sort: &[SortKey],
    pagination: Pagination,
) -> laravel::Result<EntryPage> {
    let content_type = readable.content_type;
    let matching = db::all(filters.iter().map(|filter| condition(content_type, filter)));
    let total = entries_of(content_type, locale)
        .filter(matching.clone())
        .count()
        .await?;
    let entries = sort
        .iter()
        .flat_map(|key| orderings(content_type, key))
        .fold(selected(readable, locale).filter(matching), |query, order| {
            query.order_by(order)
        })
        .offset(pagination.offset())
        .limit(pagination.per_page)
        .into_query()
        .select()
        .await?
        .iter()
        .map(|row| entry(readable, row))
        .collect::<laravel::Result<Vec<_>>>()?;
    let entries = terms::attach(readable, entries).await?;

    Ok(EntryPage { entries, total })
}

pub async fn find(readable: Readable<'_>, locale: &str, id: i64) -> laravel::Result<Option<Entry>> {
    Ok(find_many(readable, locale, &[id]).await?.pop())
}

/// Those of the ids that are entries written in the locale and not trashed, in no particular order.
pub async fn find_many(readable: Readable<'_>, locale: &str, ids: &[i64]) -> laravel::Result<Vec<Entry>> {
    let id = format!("{}.id", readable.content_type.main_table());
    let mut entries = Vec::new();

    for chunk in ids.chunks(IDS_PER_QUERY) {
        let rows = selected(readable, locale)
            .filter(col(id.as_str()).is_in(chunk.iter().copied()))
            .into_query()
            .select()
            .await?;

        for row in &rows {
            entries.push(entry(readable, row)?);
        }
    }

    terms::attach(readable, entries).await
}

/// Those of the ids that are entries of the type not trashed, whatever locales they are written in.
pub(super) async fn live_ids(content_type: &ContentType, ids: &[i64]) -> laravel::Result<Vec<i64>> {
    let mut live = Vec::new();

    for chunk in ids.chunks(IDS_PER_QUERY) {
        let found: Vec<i64> = db::table(content_type.main_table())
            .filter(col("id").is_in(chunk.iter().copied()) & col(TRASHED_COLUMN).is_null())
            .pluck("id")
            .await?;

        live.extend(found);
    }

    Ok(live)
}

/// Writes a new entry in one locale, made by the account, and answers it as stored, or writes nothing
/// at all. `values` holds the fields by name, as [`super::submission`] leaves them.
pub async fn create(
    readable: Readable<'_>,
    locale: &str,
    values: &Map<String, Value>,
    account_id: i64,
) -> laravel::Result<Entry> {
    let content_type = readable.content_type;

    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            let id = insert(content_type, locale, values, account_id).await?;
            paths::rebuild(content_type, id, Build::Created).await?;

            find(readable, locale, id)
                .await?
                .ok_or_else(|| laravel::Error::msg("the entry just written can't be read"))
        })
        .await
}

/// A [`create`] inside its caller's transaction, the entry's paths left to the caller.
pub(super) async fn insert(
    content_type: &ContentType,
    locale: &str,
    values: &Map<String, Value>,
    account_id: i64,
) -> laravel::Result<i64> {
    let now = now()?;
    let stamped = Values::new()
        .set("created_at", now)
        .set("updated_at", now)
        .set(OWNER_COLUMN, account_id);
    let main = with_fields(stamped, content_type, false, values)?;
    let id = db::table(content_type.main_table()).insert_get_id(main, "id").await?;

    insert_translation(content_type, id, locale, values).await?;
    // After the inserts, which on SQLite take the write lock a read would have to upgrade to.
    targets::refuse_missing(content_type, values, &Map::new(), Some((content_type.handle, id))).await?;
    terms::replace(content_type, id, values, &Map::new()).await?;

    Ok(id)
}

/// Writes the fields the change gives, and no others, and answers the entry as stored in the locale.
/// A translation the entry lacks is added from the change. Nothing is written where the entry is
/// trashed, or lacks the translation and the change has none to add.
pub async fn update(readable: Readable<'_>, locale: &str, id: i64, change: &Change) -> laravel::Result<Entry> {
    let content_type = readable.content_type;

    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            apply(content_type, locale, id, change).await?;
            paths::rebuild(content_type, id, Build::Updated(&[(locale, change)])).await?;

            find(readable, locale, id)
                .await?
                .ok_or_else(|| not_found(content_type, locale))
        })
        .await
}

/// An [`update`] inside its caller's transaction, the entry's paths left to the caller.
///
/// Writers of one entry take turns: the first statement is a write to its row, which holds the row
/// (and on SQLite the database) to the end of the transaction. So two updates never read-and-write
/// the same row at once, a translation is added once, and a trash cannot be undone by an update.
pub(super) async fn apply(content_type: &ContentType, locale: &str, id: i64, change: &Change) -> laravel::Result<()> {
    let main = db::table(content_type.main_table()).filter(is_live(id));

    if !hold(content_type, id).await? {
        return Err(not_found(content_type, locale));
    }

    if !change.given.contains_key(CONTENT_FIELD_NAME) {
        refuse_repeated_ids(content_type, id, locale).await?;
    }

    let held = refuse_new_references(content_type, Some(id), locale, change).await?;

    // Stamped again with the row held: a writer that waited for it would otherwise commit
    // after one whose clock was read later, and the entry's updated_at would go back.
    let stamped = with_given_fields(
        Values::new().set("updated_at", now()?),
        content_type,
        false,
        &change.given,
    )?;
    main.update(stamped).await?;

    write_translation(content_type, id, locale, change).await?;
    terms::replace(content_type, id, &change.given, &held).await?;

    Ok(())
}

/// A `422` where the content stored in the locale gives one id to two blocks, as one stored before
/// that was refused may. A write that leaves the content out keeps it, so it is asked here.
pub(super) async fn refuse_repeated_ids(content_type: &ContentType, id: i64, locale: &str) -> laravel::Result<()> {
    if content_type.blocks.is_empty() {
        return Ok(());
    }

    let stored: Vec<Option<String>> = db::table(content_type.locales_table())
        .filter(col("parent_id").eq(id))
        .filter(col("locale").eq(locale))
        .pluck(CONTENT_FIELD_NAME)
        .await?;
    let is_repeated = stored
        .into_iter()
        .flatten()
        .filter_map(|stored| unique_json::stored_document(&stored).ok())
        .any(|document| blocks::repeats_an_id(&document));

    if is_repeated {
        let mut errors = InvalidInput::new();
        errors.add(CONTENT_FIELD_NAME, "two blocks of one content have one id");

        return Err(errors.into());
    }

    Ok(())
}

/// Stamps the entry's row, which holds it to the end of the transaction. `false` where there is no
/// live entry to hold.
pub(super) async fn hold(content_type: &ContentType, id: i64) -> laravel::Result<bool> {
    let touched = db::table(content_type.main_table())
        .filter(is_live(id))
        .update(Values::new().set("updated_at", now()?))
        .await?;

    Ok(touched > 0)
}

/// Refuses a reference or an item the change adds that is not there, and answers what the fields
/// given held before the write. To be called with the row
/// held, so that what the record already holds can't change under it; `id` is `None` for a record
/// this write has just made, which holds nothing.
pub(super) async fn refuse_new_references(
    content_type: &ContentType,
    id: Option<i64>,
    locale: &str,
    change: &Change,
) -> laravel::Result<Map<String, Value>> {
    let held = match id {
        Some(id) => held_references(content_type, id, locale, &change.given).await?,
        None => Map::new(),
    };

    targets::refuse_missing(content_type, &change.given, &held, None).await?;

    Ok(held)
}

/// What the relation, terms, image and file fields given hold now, the localized ones in the locale written.
async fn held_references(
    content_type: &ContentType,
    id: i64,
    locale: &str,
    given: &Map<String, Value>,
) -> laravel::Result<Map<String, Value>> {
    let mut held = Map::new();

    for is_localized in [false, true] {
        let fields: Vec<Field> = given_fields(content_type, is_localized, given)
            .into_iter()
            .filter(|field| {
                matches!(field.kind, FieldKind::Relation(_)) || field.kind.is_media() || blocks::holds_blocks(*field)
            })
            .collect();

        if fields.is_empty() {
            continue;
        }

        let record = if is_localized {
            db::table(content_type.locales_table())
                .filter(col("parent_id").eq(id))
                .filter(col("locale").eq(locale))
        } else {
            db::table(content_type.main_table()).filter(col("id").eq(id))
        };
        let columns: Vec<String> = fields.iter().copied().map(column_name).collect();
        let rows = record.select(columns).into_query().select().await?;

        if let Some(row) = rows.first() {
            for field in fields {
                held.insert(field.name.to_owned(), value(field, row)?);
            }
        }
    }

    for field in content_type.all_fields().filter(|field| given.contains_key(field.name)) {
        if let FieldKind::Terms(relation) = field.kind {
            let mut lists = terms::lists(content_type, relation.to[0], &[id]).await?;

            held.insert(field.name.to_owned(), lists.remove(&id).unwrap_or_default().into());
        }
    }

    Ok(held)
}

pub(super) async fn write_translation(
    content_type: &ContentType,
    id: i64,
    locale: &str,
    change: &Change,
) -> laravel::Result<()> {
    let translation = db::table(content_type.locales_table())
        .filter(col("parent_id").eq(id))
        .filter(col("locale").eq(locale));

    if translation.exists().await? {
        let fields = given_fields(content_type, true, &change.given);

        // Nothing to set is no statement: an update with no values is an error.
        if fields.is_empty() {
            return Ok(());
        }

        translation
            .update(column_values(Values::new(), fields, &change.given)?)
            .await?;

        return Ok(());
    }

    match &change.new_translation {
        Some(values) => insert_translation(content_type, id, locale, values).await,
        None => Err(not_found(content_type, locale)),
    }
}

/// Moves the entry to the trash, in every locale at once: its rows stay, so its id is never given
/// to another entry. A trashed entry is not there to any read or write.
pub async fn trash(content_type: &ContentType, id: i64) -> laravel::Result<()> {
    let now = now()?;

    let trashed = db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            let marked = Values::new().set(TRASHED_COLUMN, now).set("updated_at", now);

            let trashed = db::table(content_type.main_table())
                .filter(is_live(id))
                .update(marked)
                .await?;

            if trashed > 0 {
                paths::release(content_type, id).await?;
            }

            Ok(trashed)
        })
        .await?;

    if trashed == 0 {
        return Err(Refusal::not_found(format!("there is no such {}", content_type.handle)).into());
    }

    Ok(())
}

/// Who made the entry, `None` where there is no entry of the type with that id, or it is trashed.
pub async fn owner_of(content_type: &ContentType, id: i64) -> laravel::Result<Option<Owner>> {
    // Read as a row: `value` would take a null owner for no entry.
    let rows = db::table(content_type.main_table())
        .filter(is_live(id))
        .select([OWNER_COLUMN])
        .into_query()
        .select()
        .await?;

    rows.first()
        .map(|row| Ok(Owner(row.try_get::<Option<i64>>(OWNER_COLUMN)?)))
        .transpose()
}

pub async fn is_written_in(content_type: &ContentType, id: i64, locale: &str) -> laravel::Result<bool> {
    db::table(content_type.locales_table())
        .filter(col("parent_id").eq(id))
        .filter(col("locale").eq(locale))
        .exists()
        .await
}

/// The locales the entry is written in.
pub async fn written_locales(content_type: &ContentType, id: i64) -> laravel::Result<Vec<String>> {
    db::table(content_type.locales_table())
        .filter(col("parent_id").eq(id))
        .pluck("locale")
        .await
}

pub fn now() -> laravel::Result<Timestamp> {
    Ok(Timestamp::from_second(laravel::now().timestamp().as_second())?)
}

fn is_live(id: i64) -> Condition {
    col("id").eq(id) & col(TRASHED_COLUMN).is_null()
}

pub(super) fn not_found(content_type: &ContentType, locale: &str) -> laravel::Error {
    Refusal::not_found(format!("there is no such {} in `{locale}`", content_type.handle)).into()
}

pub async fn insert_translation(
    content_type: &ContentType,
    id: i64,
    locale: &str,
    values: &Map<String, Value>,
) -> laravel::Result<()> {
    let keyed = Values::new().set("parent_id", id).set("locale", locale);
    let row = with_fields(keyed, content_type, true, values)?;

    db::table(content_type.locales_table()).insert(row).await?;

    Ok(())
}

/// `row` with the columns of the shared fields, or of the localized ones.
pub fn with_fields(
    row: Values,
    content_type: &ContentType,
    is_localized: bool,
    values: &Map<String, Value>,
) -> laravel::Result<Values> {
    let fields = content_type
        .all_fields()
        .filter(|field| field.is_localized == is_localized);

    column_values(row, fields, values)
}

/// As [`with_fields`], for the fields `values` holds only.
pub(super) fn with_given_fields(
    row: Values,
    content_type: &ContentType,
    is_localized: bool,
    values: &Map<String, Value>,
) -> laravel::Result<Values> {
    column_values(row, given_fields(content_type, is_localized, values), values)
}

fn given_fields(content_type: &ContentType, is_localized: bool, values: &Map<String, Value>) -> Vec<Field> {
    content_type
        .all_fields()
        .filter(|field| field.is_localized == is_localized && values.contains_key(field.name))
        .collect()
}

fn column_values(
    row: Values,
    fields: impl IntoIterator<Item = Field>,
    values: &Map<String, Value>,
) -> laravel::Result<Values> {
    fields.into_iter().filter(Field::is_column).try_fold(row, |row, field| {
        let value = column_value(values, field).map_err(laravel::Error::msg)?;

        Ok(row.set(column_name(field), value))
    })
}

/// The type's entries written in the locale, trashed ones left out; there is no fallback to another.
fn entries_of(content_type: &ContentType, locale: &str) -> Builder {
    let written = db::table(content_type.main_table())
        .join(content_type.locales_table(), content_type.locales_join())
        .filter(col(format!("{}.locale", content_type.locales_table())).eq(locale));

    // A global is never trashed.
    if content_type.is_global() {
        return written;
    }

    written.filter(col(format!("{}.{TRASHED_COLUMN}", content_type.main_table())).is_null())
}

pub(super) fn selected(readable: Readable, locale: &str) -> Builder {
    let content_type = readable.content_type;
    let main = content_type.main_table();
    let stamps = ["id", "created_at", "updated_at"].map(|column| format!("{main}.{column}"));
    let fields = readable.fields().filter(Field::is_column);
    let columns: Vec<String> = stamps
        .into_iter()
        .chain(fields.map(|field| content_type.qualified(field)))
        .collect();

    let entries = entries_of(content_type, locale);

    if content_type.route.is_none() {
        return entries.select(columns);
    }

    // Joined, so an entry's fields and path are read as one write left them.
    let is_its_path = col(format!("{PATHS_TABLE}.entry_id")).eq(col(format!("{main}.id")))
        & col(format!("{PATHS_TABLE}.type")).eq(content_type.handle)
        & col(format!("{PATHS_TABLE}.locale")).eq(locale);

    entries
        .left_join(PATHS_TABLE, is_its_path)
        .select(columns)
        .add_select([format!("{PATHS_TABLE}.path as uri")])
}

pub(super) fn entry(readable: Readable, row: &AnyRow) -> laravel::Result<Entry> {
    // Terms are rows of their own, which `terms::attach` adds.
    let fields = readable
        .fields()
        .filter(Field::is_column)
        .map(|field| Ok((field.name.to_owned(), value(field, row)?)))
        .collect::<laravel::Result<_>>()?;

    Ok(Entry {
        id: row.try_get("id")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        uri: match readable.content_type.route {
            Some(_) => row.try_get("uri")?,
            None => None,
        },
        fields,
    })
}

fn value(field: Field, row: &AnyRow) -> laravel::Result<Value> {
    let column = column_name(field);
    let column = column.as_str();

    Ok(match field.kind {
        FieldKind::Text | FieldKind::Textarea | FieldKind::Select(_) => json!(row.try_get::<Option<String>>(column)?),
        FieldKind::Integer | FieldKind::Image(_) | FieldKind::File(_) => json!(row.try_get::<Option<i64>>(column)?),
        FieldKind::Number => json!(row.try_get::<Option<f64>>(column)?),
        FieldKind::Boolean => json!(row.try_get::<Option<bool>>(column)?),
        FieldKind::Date => json!(row.try_get::<Option<Date>>(column)?.map(|date| date.to_string())),
        FieldKind::Moment => json!(row.try_get::<Option<Timestamp>>(column)?.map(super::payload::moment)),
        FieldKind::Relation(relation) if relation.is_single_id() => json!(row.try_get::<Option<i64>>(column)?),
        FieldKind::Relation(relation) => match row.try_get::<Option<String>>(column)? {
            Some(stored) => serde_json::from_str(&stored)?,
            None if relation.is_many => json!([]),
            None => Value::Null,
        },
        // What no write stores is no error to a read.
        FieldKind::RichText(named) => match row
            .try_get::<Option<String>>(column)?
            .map(|stored| unique_json::stored_document(&stored))
        {
            Some(Ok(document)) if !document::is_stored(&document) => Value::Null,
            Some(Ok(document)) if named.is_empty() => document,
            Some(Ok(document)) => blocks::read(document, named),
            Some(Err(_)) | None => Value::Null,
        },
        FieldKind::Terms(_) => return Err(laravel::Error::msg("a terms field has no column")),
    })
}

/// The condition one filter stands for. SQL itself leaves null out of every comparison.
fn condition(content_type: &ContentType, filter: &Filter) -> Condition {
    // Not a column for terms, which only `Holding` asks about.
    let column = col(filter.column.qualified(content_type));

    match &filter.test {
        Test::Compare(comparison, value) => {
            let value = value.clone();

            match comparison {
                Comparison::Equal => column.eq(value),
                Comparison::NotEqual => column.ne(value),
                Comparison::Less => column.lt(value),
                Comparison::LessOrEqual => column.le(value),
                Comparison::Greater => column.gt(value),
                Comparison::GreaterOrEqual => column.ge(value),
            }
        }
        Test::IsNull => column.is_null(),
        Test::IsNotNull => column.is_not_null(),
        Test::In { values, or_null } => {
            let or_null = or_null.then(|| column.clone().is_null());

            db::any([Some(column.is_in(values.clone())), or_null])
        }
        // An empty `not in` holds for null too, hence the second condition.
        Test::NotIn(values) => column.clone().is_not_in(values.clone()) & column.is_not_null(),
        Test::Holding { taxonomy, ids } => terms::holding(content_type, taxonomy, ids),
    }
}

/// The orderings one sort key stands for, in the order they apply. Text names no collation: the
/// contract leaves its order to the database.
fn orderings(content_type: &ContentType, key: &SortKey) -> Vec<Order> {
    let column = key.column.qualified(content_type);
    let directed = if key.is_descending {
        col(&column).desc()
    } else {
        col(&column).asc()
    };

    if !key.column.is_nullable() {
        return vec![directed];
    }

    // Databases disagree on where nulls sort, so a leading key puts them last in either direction...
    vec![expr(col(&column).is_null()).asc(), directed]
}
