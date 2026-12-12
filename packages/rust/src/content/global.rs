//! The one record of a global, read and written. A global holds nothing until it is written, and is
//! written per locale as an entry is translated; its main row is unique on `site_id`.

use laravel::db::{self, Builder, Values, col};

use super::change::Change;
use super::content_type::ContentType;
use super::readable::Readable;
use super::store::{self, Entry, WRITE_ATTEMPTS};
use super::table::{GLOBAL_SITE, SITE_COLUMN};

/// The global in the locale, `None` where it is not written in it: there is no fallback.
pub async fn find(readable: Readable<'_>, locale: &str) -> laravel::Result<Option<Entry>> {
    store::selected(readable, locale)
        .into_query()
        .select()
        .await?
        .first()
        .map(|row| store::entry(readable, row))
        .transpose()
}

/// The locales the global is written in, none before its first write. One read, so what a caller
/// derives from it agrees with itself; and what is written is never taken back.
pub async fn written_locales(global: &ContentType) -> laravel::Result<Vec<String>> {
    db::table(global.locales_table()).pluck("locale").await
}

/// Writes the fields the change gives, and no others, and answers the global as stored in the locale,
/// with whether this write is the one that made the record. A locale it lacks, or the global itself, is written from the change. Nothing is written where the
/// change cannot add what is missing.
///
/// Writers take turns on the record: the first statement is a write to its row, as for an entry. A
/// first write inserts the row only where no other has, so racing first writes make one record.
pub async fn write(readable: Readable<'_>, locale: &str, change: &Change) -> laravel::Result<(Entry, bool)> {
    let global = readable.content_type;

    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            let is_new = hold_record(global, change).await?;
            let id = record_id(global).await?;

            store::refuse_new_references(global, (!is_new).then_some(id), locale, change).await?;
            write_shared(global, change).await?;
            store::write_translation(global, id, locale, change).await?;

            let entry = find(readable, locale)
                .await?
                .ok_or_else(|| store::not_found(global, locale))?;

            Ok((entry, is_new))
        })
        .await
}

/// Stamps the record, which holds its row to the end of the transaction. `false` where the global
/// was never written.
pub(super) async fn hold(global: &ContentType) -> laravel::Result<bool> {
    let touched = record(global)
        .update(Values::new().set("updated_at", store::now()?))
        .await?;

    Ok(touched > 0)
}

/// Stamps the record, which holds its row, inserting it first where there is none. Says whether
/// this write is the one that made it.
async fn hold_record(global: &ContentType, change: &Change) -> laravel::Result<bool> {
    if hold(global).await? {
        return Ok(false);
    }

    let new_record = change
        .new_record
        .as_ref()
        .ok_or_else(|| laravel::Error::msg("the global is not written, and the write has no values for it"))?;
    let now = store::now()?;
    let first = Values::new()
        .set(SITE_COLUMN, GLOBAL_SITE)
        .set("created_at", now)
        .set("updated_at", now);

    // Ignored where another first write got there between the statements; the given fields are
    // then written over what it stored.
    let inserted = db::table(global.main_table())
        .insert_or_ignore(store::with_fields(first, global, false, new_record)?)
        .await?;

    if !hold(global).await? {
        return Err(laravel::Error::msg("the global just written can't be found"));
    }

    Ok(inserted > 0)
}

/// Writes the shared fields given. The stamp is made again here, with the row held, so a writer that
/// waited is never stamped before the one it waited for.
async fn write_shared(global: &ContentType, change: &Change) -> laravel::Result<()> {
    let stamped = store::with_given_fields(
        Values::new().set("updated_at", store::now()?),
        global,
        false,
        &change.given,
    )?;

    record(global).update(stamped).await?;

    Ok(())
}

fn record(global: &ContentType) -> Builder {
    db::table(global.main_table()).filter(col(SITE_COLUMN).eq(GLOBAL_SITE))
}

async fn record_id(global: &ContentType) -> laravel::Result<i64> {
    record(global)
        .value("id")
        .await?
        .ok_or_else(|| laravel::Error::msg("the global just written can't be found"))
}
