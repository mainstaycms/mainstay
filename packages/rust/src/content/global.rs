//! The one record of a global, read and written. A global holds nothing until it is written, and is
//! written per locale as an entry is translated; its main row is unique on `site_id`.

use laravel::db::{self, Values, col};

use super::change::Change;
use super::content_type::ContentType;
use super::readable::Readable;
use super::store::{self, Entry};
use super::table::{GLOBAL_SITE, SITE_COLUMN};

/// How often a write is run again where the database cancels it for a deadlock or a lock it could
/// not wait for. A write that lost a first-write race on MySQL is one such.
const WRITE_ATTEMPTS: u32 = 5;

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

/// Writes the fields the change gives, and no others, and answers the global as stored in the locale.
/// A locale it lacks, or the global itself, is written from the change. Nothing is written where the
/// change cannot add what is missing.
///
/// Writers take turns on the record: the first statement is a write to its row, as for an entry. A
/// first write inserts the row only where no other has, so racing first writes make one record.
pub async fn write(readable: Readable<'_>, locale: &str, change: &Change) -> laravel::Result<Entry> {
    let global = readable.content_type;

    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            hold_record(global, change).await?;
            let id = record_id(global).await?;

            store::write_translation(global, id, locale, change).await?;

            find(readable, locale)
                .await?
                .ok_or_else(|| store::not_found(global, locale))
        })
        .await
}

/// Stamps the record and writes its shared fields given, inserting it first where there is none. The
/// stamp is made a second time once the row is held, so a writer that waited is never stamped before
/// the one it waited for.
async fn hold_record(global: &ContentType, change: &Change) -> laravel::Result<()> {
    let main = || db::table(global.main_table()).filter(col(SITE_COLUMN).eq(GLOBAL_SITE));
    let write_given = async || {
        let stamped = store::with_given_fields(
            Values::new().set("updated_at", store::now()?),
            global,
            false,
            &change.given,
        )?;

        main().update(stamped).await
    };

    if write_given().await? == 0 {
        let record = change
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
        db::table(global.main_table())
            .insert_or_ignore(store::with_fields(first, global, false, record)?)
            .await?;

        if write_given().await? == 0 {
            return Err(laravel::Error::msg("the global just written can't be found"));
        }
    }

    main().update(Values::new().set("updated_at", store::now()?)).await?;

    Ok(())
}

async fn record_id(global: &ContentType) -> laravel::Result<i64> {
    db::table(global.main_table())
        .filter(col(SITE_COLUMN).eq(GLOBAL_SITE))
        .value("id")
        .await?
        .ok_or_else(|| laravel::Error::msg("the global just written can't be found"))
}
