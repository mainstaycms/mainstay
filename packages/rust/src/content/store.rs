use laravel::db::{self, AnyRow, Builder, Order, col, expr};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Map, Value, json};

use super::content_type::ContentType;
use super::field::{Field, FieldKind};
use super::listing::{Pagination, SortColumn, SortKey};
use super::readable::Readable;
use super::table::column_name;

pub struct Entry {
    pub id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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
    sort: &[SortKey],
    pagination: Pagination,
) -> laravel::Result<EntryPage> {
    let content_type = readable.content_type;
    let total = entries_of(content_type, locale).count().await?;
    let entries = sort
        .iter()
        .flat_map(|key| orderings(content_type, key))
        .fold(selected(readable, locale), |query, order| query.order_by(order))
        .offset(pagination.offset())
        .limit(pagination.per_page)
        .into_query()
        .select()
        .await?
        .iter()
        .map(|row| entry(readable, row))
        .collect::<laravel::Result<_>>()?;

    Ok(EntryPage { entries, total })
}

pub async fn find(readable: Readable<'_>, locale: &str, id: i64) -> laravel::Result<Option<Entry>> {
    let content_type = readable.content_type;

    selected(readable, locale)
        .filter(col(format!("{}.id", content_type.main_table())).eq(id))
        .into_query()
        .select()
        .await?
        .first()
        .map(|row| entry(readable, row))
        .transpose()
}

/// The type's entries written in the locale; there is no fallback to another.
fn entries_of(content_type: &ContentType, locale: &str) -> Builder {
    db::table(content_type.main_table())
        .join(content_type.locales_table(), content_type.locales_join())
        .filter(col(format!("{}.locale", content_type.locales_table())).eq(locale))
}

fn selected(readable: Readable, locale: &str) -> Builder {
    let content_type = readable.content_type;
    let main = content_type.main_table();
    let stamps = ["id", "created_at", "updated_at"].map(|column| format!("{main}.{column}"));
    let columns: Vec<String> = stamps
        .into_iter()
        .chain(readable.fields().map(|field| content_type.qualified(field)))
        .collect();

    entries_of(content_type, locale).select(columns)
}

fn entry(readable: Readable, row: &AnyRow) -> laravel::Result<Entry> {
    let fields = readable
        .fields()
        .map(|field| Ok((field.name.to_owned(), value(field, row)?)))
        .collect::<laravel::Result<_>>()?;

    Ok(Entry {
        id: row.try_get("id")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        fields,
    })
}

fn value(field: Field, row: &AnyRow) -> laravel::Result<Value> {
    let column = column_name(field);
    let column = column.as_str();

    Ok(match field.kind {
        FieldKind::Text | FieldKind::Textarea | FieldKind::Select(_) => json!(row.try_get::<Option<String>>(column)?),
        FieldKind::Integer => json!(row.try_get::<Option<i64>>(column)?),
        FieldKind::Number => json!(row.try_get::<Option<f64>>(column)?),
        FieldKind::Boolean => json!(row.try_get::<Option<bool>>(column)?),
        FieldKind::Date => json!(row.try_get::<Option<Date>>(column)?.map(|date| date.to_string())),
        FieldKind::Moment => json!(row.try_get::<Option<Timestamp>>(column)?.map(super::payload::moment)),
    })
}

/// The orderings one sort key stands for, in the order they apply. Text names no collation: the
/// contract leaves its order to the database.
fn orderings(content_type: &ContentType, key: &SortKey) -> Vec<Order> {
    let main = content_type.main_table();
    let (column, can_be_absent) = match key.column {
        SortColumn::Id => (format!("{main}.id"), false),
        SortColumn::CreatedAt => (format!("{main}.created_at"), false),
        SortColumn::UpdatedAt => (format!("{main}.updated_at"), false),
        SortColumn::Field(field) => (content_type.qualified(field), !field.is_required),
    };
    let directed = if key.is_descending {
        col(&column).desc()
    } else {
        col(&column).asc()
    };

    if !can_be_absent {
        return vec![directed];
    }

    // Databases disagree on where nulls sort, so a leading key puts them last in either direction...
    vec![expr(col(&column).is_null()).asc(), directed]
}
