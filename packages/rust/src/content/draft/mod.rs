//! Drafts: changes to an entry or a global that are not live yet. A draft is one row holding only
//! what differs from what is live, localized values by their locale. Nothing but the draft routes
//! reads it.
//!
//! A save, a publish and a discard each begin their transaction with a write to the draft's row, so
//! they take turns on it, as writers of an entry do.

pub mod publish;
pub mod save;
pub mod view;

use std::collections::BTreeMap;

use laravel::db::{self, Builder, Values, col};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::field::Field;
use super::owner::Owner;
use super::refusal::Refusal;
use super::store::{self, WRITE_ATTEMPTS};
use super::unique_json;

pub const DRAFTS_TABLE: &str = "mainstay_drafts";
/// The `entry_id` of a global's draft: no entry has it.
const GLOBAL_ENTRY: i64 = 0;

/// What a draft changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A live entry, by its id.
    Entry(i64),
    NewEntry,
    Global,
}

/// Whose a draft is, which is what decides who may reach it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftOf {
    /// A live entry's draft is the entry's, whoever saved it.
    Entry(Owner),
    /// `None` where the draft is only now being started.
    NewEntry(Option<Owner>),
    Global,
}

/// What a draft holds, by field name.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Held {
    pub fields: Map<String, Value>,
    /// A locale the draft adds is here even with no field.
    pub locales: BTreeMap<String, Map<String, Value>>,
}

impl Held {
    /// The value held for the field as read in the locale.
    pub fn get(&self, field: Field, locale: &str) -> Option<&Value> {
        let values = if field.is_localized {
            self.locales.get(locale)?
        } else {
            &self.fields
        };

        values.get(field.name)
    }

    /// Drops the locales held with no field that are written by now, by this or by a write since:
    /// the draft no longer adds them.
    pub fn forget_written(&mut self, written: &[String]) {
        self.locales
            .retain(|locale, values| !values.is_empty() || !written.contains(locale));
    }

    pub fn holds_internal(&self, content_type: &ContentType) -> bool {
        content_type
            .all_fields()
            .filter(|field| field.is_internal)
            .any(|field| {
                self.fields.contains_key(field.name)
                    || self.locales.values().any(|values| values.contains_key(field.name))
            })
    }

    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.locales.is_empty()
    }
}

#[derive(Debug)]
pub struct Draft {
    pub id: i64,
    pub content_type: String,
    entry_id: Option<i64>,
    /// Who started it.
    pub owner: Owner,
    pub held: Held,
    pub updated_at: Timestamp,
}

impl Draft {
    /// `None` for a row its type's shape no longer reads.
    pub fn subject(&self, content_type: &ContentType) -> Option<Subject> {
        match self.entry_id {
            Some(GLOBAL_ENTRY) => content_type.is_global().then_some(Subject::Global),
            _ if content_type.is_global() => None,
            Some(id) => Some(Subject::Entry(id)),
            None => Some(Subject::NewEntry),
        }
    }
}

pub async fn find(id: i64) -> laravel::Result<Option<Draft>> {
    first(row(id)).await
}

/// As [`find`], read with the row locked. A locking read also sees what is committed now, and on
/// MySQL opens no snapshot ahead of the rows a publish has still to hold.
async fn find_locked(id: i64) -> laravel::Result<Option<Draft>> {
    first(row(id).lock_for_update()).await
}

/// The one draft of a live entry or of a global.
pub async fn find_for(content_type: &ContentType, subject: Subject) -> laravel::Result<Option<Draft>> {
    let entry_id = match subject {
        Subject::Entry(id) => id,
        Subject::Global => GLOBAL_ENTRY,
        Subject::NewEntry => return Ok(None),
    };

    first(
        db::table(DRAFTS_TABLE)
            .filter(col("type").eq(content_type.handle))
            .filter(col("entry_id").eq(entry_id)),
    )
    .await
}

/// Deletes the draft and nothing else: a `404` where it is already gone.
pub async fn discard(id: i64) -> laravel::Result<()> {
    let discarded = db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| row(id).delete().await)
        .await?;

    if discarded == 0 {
        return Err(gone());
    }

    Ok(())
}

pub fn gone() -> laravel::Error {
    Refusal::not_found("there is no such draft").into()
}

fn row(id: i64) -> Builder {
    db::table(DRAFTS_TABLE).filter(col("id").eq(id))
}

/// Stamps the draft's row, which holds it to the end of the transaction. `false` where it is gone.
async fn hold(id: i64) -> laravel::Result<bool> {
    let touched = row(id).update(Values::new().set("updated_at", store::now()?)).await?;

    Ok(touched > 0)
}

async fn first(query: Builder) -> laravel::Result<Option<Draft>> {
    let rows = query
        .select(["id", "type", "entry_id", "owner_id", "changes", "updated_at"])
        .into_query()
        .select()
        .await?;

    rows.first()
        .map(|row| {
            let changes: String = row.try_get("changes")?;

            Ok(Draft {
                id: row.try_get("id")?,
                content_type: row.try_get("type")?,
                entry_id: row.try_get("entry_id")?,
                owner: Owner(row.try_get("owner_id")?),
                held: unique_json::stored_draft(&changes)?,
                updated_at: row.try_get("updated_at")?,
            })
        })
        .transpose()
}
