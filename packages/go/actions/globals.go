package actions

import (
	"context"
	"fmt"
	"net/http"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/web"

	"mainstay/content"
)

// A global's table holds one record, which every write names by this column,
// and its unique index keeps it one.
const (
	siteColumn = "site_id"
	theSite    = 1
)

// GlobalLocales are the locales a global is written in, none until its first
// write.
func GlobalLocales(ctx context.Context, declared content.Type) ([]string, error) {
	return db.Table(declared.LocalesTable()).OrderBy("locale").Pluck[string](ctx, "locale")
}

// GlobalNotWrittenIn is the 404 for a global read or written in a locale it is
// not written in.
func GlobalNotWrittenIn(declared content.Type, locale string) error {
	return web.Errorf(http.StatusNotFound, "The global %s is not written in %s.", declared.Handle, locale)
}

// FindGlobal answers 404 where the global is not written in the locale.
func FindGlobal(ctx context.Context, declared content.Type, locale string) (content.Entry, error) {
	records, err := readEntries(ctx, declared, locale, entriesOf(declared, locale))
	if err != nil {
		return content.Entry{}, err
	}
	if len(records) == 0 {
		return content.Entry{}, GlobalNotWrittenIn(declared, locale)
	}

	return records[0], nil
}

// WriteGlobal writes the fields an update names, the locale it adds, and the
// record it creates, all or nothing, and returns the global as it reads back in
// the update's locale. Only the named columns are written, never a row read
// earlier, so writes that name other fields all keep theirs.
//
// Whoever writes first creates the record, and whoever races it finds it there:
// the unique site makes the insert a lock on the row, and every writer then
// holds that row before it touches anything else, so they queue in one order.
// A target the global does not hold yet and that is not there is
// content.FieldErrors, which takes the whole write back, a first one included.
// The update was read against the locales written before the request, and a
// global only ever gains locales, so an update that read too little only asks
// for more.
func WriteGlobal(ctx context.Context, declared content.Type, update content.Update) (content.Entry, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (content.Entry, error) {
		now := writeTime(ctx)
		if update.Creating() {
			if err := createGlobalRecord(ctx, declared, update, now); err != nil {
				return content.Entry{}, fmt.Errorf("creating the %s record: %w", declared.Handle, err)
			}
		}

		record, err := lockGlobalRecord(ctx, declared)
		if err != nil {
			return content.Entry{}, fmt.Errorf("holding the %s record: %w", declared.Handle, err)
		}

		held := nothingHeld
		if !update.Creating() {
			held = storedValues(ctx, declared, record.ID, update.Locale)
		}
		if err := checkTargets(ctx, declared, update.Given(), held); err != nil {
			return content.Entry{}, err
		}

		if err := writeGlobalRecord(ctx, declared, record, now, update); err != nil {
			return content.Entry{}, err
		}

		return FindGlobal(ctx, declared, update.Locale)
	})
}

// writeGlobalRecord writes what the updates name to the record held, the shared
// fields being the first's. The clock was read before the row was held, which a
// writer that waited for it may have stamped since: the stamp never goes back.
func writeGlobalRecord(ctx context.Context, declared content.Type, record heldRecord, now time.Time, updates ...content.Update) error {
	shared := givenColumns(declared, updates[0].Shared)
	shared["updated_at"] = later(now, record.UpdatedAt)
	if _, err := globalRecord(declared).Update(ctx, shared); err != nil {
		return fmt.Errorf("updating the %s record: %w", declared.Handle, err)
	}
	for _, update := range updates {
		if err := writeTranslation(ctx, declared, record.ID, update); err != nil {
			return fmt.Errorf("writing the %s global in %s: %w", declared.Handle, update.Locale, err)
		}
	}

	return nil
}

func globalRecord(declared content.Type) *db.Query {
	return db.Table(declared.Table()).Where(siteColumn, "=", theSite)
}

// createGlobalRecord inserts the record, or finds it there, by a write to a column
// that holds what it did, which takes the row either way.
func createGlobalRecord(ctx context.Context, declared content.Type, update content.Update, now time.Time) error {
	record := givenColumns(declared, update.Record)
	record[siteColumn], record["created_at"], record["updated_at"] = theSite, now, now
	_, err := db.Table(declared.Table()).Upsert(ctx, []db.Values{record}, []string{siteColumn}, []string{siteColumn})

	return err
}

type heldRecord struct {
	ID        int64     `db:"id"`
	UpdatedAt time.Time `db:"updated_at"`
}

func lockGlobalRecord(ctx context.Context, declared content.Type) (heldRecord, error) {
	return globalRecord(declared).LockForUpdate().Select("id", "updated_at").First[heldRecord](ctx)
}

func later(first, second time.Time) time.Time {
	if second.After(first) {
		return second
	}

	return first
}
