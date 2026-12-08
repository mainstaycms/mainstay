use laravel::db::{self, AnyRow, Builder, Condition, Order, Values, col, expr};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Map, Value, json};

use super::content_type::ContentType;
use super::field::{Field, FieldKind};
use super::filter::{Comparison, Filter, Test};
use super::listing::{Pagination, SortKey};
use super::readable::Readable;
use super::seed::column_value;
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

/// Writes a new entry in one locale and answers it as stored, or writes nothing at all. `values`
/// holds the fields by name, as [`super::submission`] leaves them.
pub async fn create(readable: Readable<'_>, locale: &str, values: &Map<String, Value>) -> laravel::Result<Entry> {
    let content_type = readable.content_type;
    let now = Timestamp::from_second(laravel::now().timestamp().as_second())?;

    db::transaction(async |_| {
        let stamped = Values::new().set("created_at", now).set("updated_at", now);
        let main = with_fields(stamped, content_type, false, values)?;
        let id = db::table(content_type.main_table()).insert_get_id(main, "id").await?;

        insert_translation(content_type, id, locale, values).await?;

        find(readable, locale, id)
            .await?
            .ok_or_else(|| laravel::Error::msg("the entry just written can't be read"))
    })
    .await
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
    content_type
        .fields_with_title()
        .filter(|field| field.is_localized == is_localized)
        .try_fold(row, |row, field| {
            let value = column_value(values, field).map_err(laravel::Error::msg)?;

            Ok(row.set(column_name(field), value))
        })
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

/// The condition one filter stands for. SQL itself leaves null out of every comparison.
fn condition(content_type: &ContentType, filter: &Filter) -> Condition {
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
