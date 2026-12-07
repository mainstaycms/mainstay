use laravel::db;

use super::field::{FieldDeclaration, FieldKind};
use super::listing::{Pagination, SortColumn, SortKey};
use super::refusal::Refusal;
use super::type_declaration::TypeDeclaration;
use crate::models::{Entry, EntryType};

pub struct EntryPage {
    pub entries: Vec<Entry>,
    pub total: u64,
}

pub async fn page_of(type_handle: &str, sort: &[SortKey], pagination: Pagination) -> laravel::Result<EntryPage> {
    let of_type = Entry::query().filter(Entry::entry_type.eq(type_handle));
    let total = of_type.count().await?;

    let entries = sort
        .iter()
        .flat_map(orderings)
        .fold(of_type, |query, order| query.order_by(order))
        .offset(pagination.offset())
        .limit(pagination.per_page)
        .get()
        .await?;

    Ok(EntryPage { entries, total })
}

pub async fn find(type_handle: &str, entry_id: i64) -> laravel::Result<Option<Entry>> {
    Entry::query()
        .filter(Entry::entry_type.eq(type_handle))
        .filter(Entry::entry_id.eq(entry_id))
        .first()
        .await
}

/// The orderings one sort key stands for, in the order they apply.
fn orderings(key: &SortKey) -> Vec<db::Order> {
    let is_descending = key.is_descending;

    match &key.column {
        SortColumn::Id => vec![directed(Entry::entry_id.asc(), Entry::entry_id.desc(), is_descending)],
        SortColumn::CreatedAt => vec![directed(
            Entry::created_at.asc(),
            Entry::created_at.desc(),
            is_descending,
        )],
        SortColumn::UpdatedAt => vec![directed(
            Entry::updated_at.asc(),
            Entry::updated_at.desc(),
            is_descending,
        )],
        SortColumn::Field(field) => field_orderings(field, is_descending),
    }
}

fn directed(ascending: db::Order, descending: db::Order, is_descending: bool) -> db::Order {
    if is_descending { descending } else { ascending }
}

/// Postgres sorts nulls first when descending, so absent values get their own leading key to stay
/// last in either direction.
fn field_orderings(field: &FieldDeclaration, is_descending: bool) -> Vec<db::Order> {
    let name = field.name.as_str();
    let is_absent = db::raw!("(\"fields\" ->> {name}) is null");

    vec![
        is_absent.into(),
        directed(stored_value(field).into(), stored_value(field).desc(), is_descending),
    ]
}

/// The stored JSON scalar as the SQL type that orders like the field does. Text names no collation:
/// the contract leaves its order to the database.
fn stored_value(field: &FieldDeclaration) -> db::Raw {
    let name = field.name.as_str();

    match field.kind {
        FieldKind::Integer => db::raw!("(\"fields\" ->> {name})::bigint"),
        FieldKind::Number => db::raw!("(\"fields\" ->> {name})::double precision"),
        FieldKind::Boolean => db::raw!("(\"fields\" ->> {name})::boolean"),
        FieldKind::Text | FieldKind::Textarea | FieldKind::Date | FieldKind::Moment | FieldKind::Select => {
            db::raw!("(\"fields\" ->> {name})")
        }
    }
}

pub async fn declared_type(handle: &str) -> laravel::Result<TypeDeclaration> {
    // Postgres cannot store a NUL in text, so such a handle would fail the lookup instead of missing.
    if handle.contains('\0') {
        return Err(Refusal::not_found(format!("there is no type `{}`", handle.escape_debug())).into());
    }

    let entry_type = EntryType::find(handle.to_owned())
        .await?
        .ok_or_else(|| Refusal::not_found(format!("there is no type `{handle}`")))?;

    Ok(entry_type.declaration())
}
