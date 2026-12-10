//! The terms an entry holds, kept as rows of its taxonomy's `_entries` table: one to a term, with
//! its place in the entry's list. Everything else about a terms field is a list relation's.

use std::collections::HashMap;

use laravel::db::{self, Condition, Values, col};
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::field::FieldKind;
use super::readable::Readable;
use super::store::{Entry, IDS_PER_QUERY};
use super::table::{TRASHED_COLUMN, term_entries_table};

/// How many rows one insert writes, at four parameters a row.
const ROWS_PER_INSERT: usize = 5_000;

/// The entries with each terms field the caller may see, one query per field however many entries
/// and terms there are.
pub async fn attach(readable: Readable<'_>, mut entries: Vec<Entry>) -> laravel::Result<Vec<Entry>> {
    let ids: Vec<i64> = entries.iter().map(|entry| entry.id).collect();

    for field in readable.fields() {
        let FieldKind::Terms(terms) = field.kind else {
            continue;
        };
        let mut lists = lists(readable.content_type, terms.to[0], &ids).await?;

        for entry in &mut entries {
            let held = lists.remove(&entry.id).unwrap_or_default();

            entry.fields.insert(field.name.to_owned(), held.into());
        }
    }

    Ok(entries)
}

/// The term ids of the taxonomy each of the entries holds, in their order. Each entry's list is
/// read by one statement, so it is one write's list whole.
pub async fn lists(
    content_type: &ContentType,
    taxonomy: &str,
    entry_ids: &[i64],
) -> laravel::Result<HashMap<i64, Vec<i64>>> {
    let table = term_entries_table(taxonomy);
    let mut lists: HashMap<i64, Vec<i64>> = HashMap::new();

    for chunk in entry_ids.chunks(IDS_PER_QUERY) {
        let rows = db::table(table.as_str())
            .filter(col("entry_type").eq(content_type.handle))
            .filter(col("entry_id").is_in(chunk.iter().copied()))
            .order_by(col("entry_id").asc())
            .order_by(col("position").asc())
            .select(["entry_id", "term_id"])
            .into_query()
            .select()
            .await?;

        for row in &rows {
            let entry_id = row.try_get("entry_id")?;

            lists.entry(entry_id).or_default().push(row.try_get("term_id")?);
        }
    }

    Ok(lists)
}

/// Writes the lists `given` holds in place of what `held` says is stored. To be called inside the
/// write's transaction with the entry's row held, so racing writers leave one whole list.
pub async fn replace(
    content_type: &ContentType,
    entry_id: i64,
    given: &Map<String, Value>,
    held: &Map<String, Value>,
) -> laravel::Result<()> {
    for field in content_type.all_fields() {
        let (FieldKind::Terms(terms), Some(list)) = (field.kind, given.get(field.name)) else {
            continue;
        };
        let table = term_entries_table(terms.to[0]);
        let ids: Vec<i64> = terms.targets(list).map(|(_, id)| id).collect();
        let held: Vec<i64> = held
            .get(field.name)
            .into_iter()
            .flat_map(|stored| terms.targets(stored))
            .map(|(_, id)| id)
            .collect();

        if ids == held {
            continue;
        }

        // Only where there are rows: on MySQL a delete matching none locks the gap, which
        // deadlocks entries written side by side.
        if !held.is_empty() {
            db::table(table.as_str())
                .filter(col("entry_type").eq(content_type.handle))
                .filter(col("entry_id").eq(entry_id))
                .delete()
                .await?;
        }

        let rows: Vec<Values> = ids
            .iter()
            .zip(0_i64..)
            .map(|(term_id, position)| {
                Values::new()
                    .set("term_id", *term_id)
                    .set("entry_type", content_type.handle)
                    .set("entry_id", entry_id)
                    .set("position", position)
            })
            .collect();
        let mut rows = rows.into_iter().peekable();

        while rows.peek().is_some() {
            let chunk: Vec<Values> = rows.by_ref().take(ROWS_PER_INSERT).collect();

            db::table(table.as_str()).insert(chunk).await?;
        }
    }

    Ok(())
}

/// The condition that an entry holds one of these terms. A trashed term matches nothing.
pub fn holding(content_type: &ContentType, taxonomy: &str, ids: &[i64]) -> Condition {
    let live = db::table(taxonomy.to_owned())
        .filter(col("id").is_in(ids.iter().copied()) & col(TRASHED_COLUMN).is_null())
        .select(["id"]);
    let holders = db::table(term_entries_table(taxonomy))
        .filter(col("entry_type").eq(content_type.handle))
        .filter(col("term_id").is_in(live))
        .select(["entry_id"]);

    col(format!("{}.id", content_type.main_table())).is_in(holders)
}
