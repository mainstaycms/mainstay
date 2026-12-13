package actions

import (
	"context"
	"errors"
	"fmt"
	"maps"
	"net/http"
	"slices"

	"go.laravel.com/db"
	"go.laravel.com/web"

	"mainstay/content"
)

// Published is what a publish made live, read in the first locale it wrote.
type Published struct {
	Locale string
	Entry  content.Entry
}

// PublishDraft writes what the draft holds live and deletes it, all or nothing.
// seen is the type as the publisher knows it: a draft holding a field outside it
// is a 403. The draft's row is held first, so of publishes that race one finds
// it and the others a 404, and what is judged is what is written.
func PublishDraft(ctx context.Context, seen, declared content.Type, locales content.Locales, id int64) (Published, error) {
	published, err := publishHeld(ctx, seen, declared, locales, id)
	if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
		return Published{}, unnamed(invalid)
	}

	return published, err
}

// unnamed is the faults of a publish told by field alone. A publisher may not
// read the draft, and a fault's own words can repeat what it holds.
func unnamed(invalid content.FieldErrors) content.FieldErrors {
	faults := content.FieldErrors{}
	for name := range invalid {
		faults[name] = []string{name + " is not taken as the draft holds it"}
	}

	return faults
}

func publishHeld(ctx context.Context, seen, declared content.Type, locales content.Locales, id int64) (Published, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (Published, error) {
		draft, err := lockDraft(ctx, id)
		if err != nil {
			return Published{}, err
		}
		if err := requireSeen(seen, declared, draft.Held); err != nil {
			return Published{}, err
		}
		// One the site no longer has would be dropped with the draft.
		for locale := range draft.Held.Locales {
			if !slices.Contains(locales, locale) {
				return Published{}, web.Errorf(http.StatusUnprocessableEntity, "This draft holds a locale the site no longer has.")
			}
		}

		var published Published
		switch {
		case declared.IsGlobal():
			published, err = publishGlobal(ctx, declared, locales, draft.Held)
		case draft.IsNew():
			published, err = publishNewEntry(ctx, declared, locales, draft)
		default:
			published, err = publishEntry(ctx, declared, locales, *draft.EntryID, draft.Held)
		}
		if err != nil {
			return Published{}, err
		}

		return published, deleteDraft(ctx, id)
	})
}

func requireSeen(seen, declared content.Type, held content.Held) error {
	buckets := []map[string]string{held.Shared}
	for _, bucket := range held.Locales {
		buckets = append(buckets, bucket)
	}
	for _, bucket := range buckets {
		for name := range bucket {
			if field, found := declared.Field(name); found && field.Internal {
				if _, sees := seen.Field(name); !sees {
					return web.Errorf(http.StatusForbidden, "This draft holds an internal field, which only an editor publishes.")
				}
			}
		}
	}

	return nil
}

// publishNewEntry creates the entry in every locale the draft holds, with one
// stamp, owned by the account that started the draft.
func publishNewEntry(ctx context.Context, declared content.Type, locales content.Locales, draft Draft) (Published, error) {
	updates, err := declared.Publication(draft.Held, locales, nil)
	if err != nil {
		return Published{}, err
	}
	if err := checkPublication(ctx, declared, updates, func(string) func(content.Field) ([]content.Ref, error) { return nothingHeld }); err != nil {
		return Published{}, err
	}

	now := writeTime(ctx)
	values := maps.Clone(updates[0].Record)
	maps.Copy(values, updates[0].Translation)
	shared := columnsOf(declared, values, false)
	shared["created_at"], shared["updated_at"], shared[ownerColumn] = now, now, draft.OwnerID
	id, err := db.Table(declared.Table()).InsertGetID(ctx, shared)
	if err != nil {
		return Published{}, fmt.Errorf("publishing a new %s: %w", declared.Handle, err)
	}
	for _, update := range updates {
		if err := insertTranslation(ctx, declared, id, update.Locale, update.Translation); err != nil {
			return Published{}, fmt.Errorf("publishing a new %s in %s: %w", declared.Handle, update.Locale, err)
		}
	}
	if err := settlePaths(ctx, declared, id, everyLocale); err != nil {
		return Published{}, err
	}
	entry, err := FindEntry(ctx, declared, updates[0].Locale, id)

	return Published{Locale: updates[0].Locale, Entry: entry}, err
}

func publishEntry(ctx context.Context, declared content.Type, locales content.Locales, id int64, held content.Held) (Published, error) {
	// The entry's row is taken as an update takes it, so a trashed one is a 404
	// that revives nothing, and what is read next stays as it is read.
	if err := takeEntry(ctx, declared, id); err != nil {
		return Published{}, err
	}

	record, err := FindEntryRecord(ctx, declared, id)
	if err != nil {
		return Published{}, err
	}
	updates, err := declared.Publication(held, locales, record.WrittenIn)
	if err != nil {
		return Published{}, err
	}
	stored := func(locale string) func(content.Field) ([]content.Ref, error) {
		return storedRefs(ctx, declared, id, locale)
	}
	if err := checkPublication(ctx, declared, updates, stored); err != nil {
		return Published{}, err
	}

	if err := writeEntry(ctx, declared, id, updates...); err != nil {
		return Published{}, err
	}
	if err := settlePaths(ctx, declared, id, pathsOwed(declared, updates...)); err != nil {
		return Published{}, err
	}
	entry, err := FindEntry(ctx, declared, updates[0].Locale, id)

	return Published{Locale: updates[0].Locale, Entry: entry}, err
}

func publishGlobal(ctx context.Context, declared content.Type, locales content.Locales, held content.Held) (Published, error) {
	// No plain read comes before the record is held, as a PUT's does not: MySQL
	// would answer it, and every later one, from before a racing first write.
	var written []string
	_, err := lockGlobalRecord(ctx, declared)
	_, unwritten := errors.AsType[*db.NotFoundError](err)
	switch {
	case err == nil:
		if written, err = GlobalLocales(ctx, declared); err != nil {
			return Published{}, err
		}
	case !unwritten:
		return Published{}, fmt.Errorf("holding the %s record: %w", declared.Handle, err)
	}

	updates, err := declared.Publication(held, locales, written)
	if err != nil {
		return Published{}, err
	}
	now := writeTime(ctx)
	if updates[0].Creating() {
		if err := createGlobalRecord(ctx, declared, updates[0], now); err != nil {
			return Published{}, fmt.Errorf("creating the %s record: %w", declared.Handle, err)
		}
	}
	record, err := lockGlobalRecord(ctx, declared)
	if err != nil {
		return Published{}, fmt.Errorf("holding the %s record: %w", declared.Handle, err)
	}
	stored := func(locale string) func(content.Field) ([]content.Ref, error) {
		if len(written) == 0 {
			return nothingHeld
		}

		return storedRefs(ctx, declared, record.ID, locale)
	}
	if err := checkPublication(ctx, declared, updates, stored); err != nil {
		return Published{}, err
	}

	if err := writeGlobalRecord(ctx, declared, record, now, updates...); err != nil {
		return Published{}, err
	}
	entry, err := FindGlobal(ctx, declared, updates[0].Locale)

	return Published{Locale: updates[0].Locale, Entry: entry}, err
}

// checkPublication refuses a target that is not there in any locale published,
// with the faults of all of them together, before any is written.
func checkPublication(ctx context.Context, declared content.Type, updates []content.Update, held func(locale string) func(content.Field) ([]content.Ref, error)) error {
	faults := content.FieldErrors{}
	for _, update := range updates {
		// What a new entry or locale holds beside what the draft gave is no
		// reference, as a relation has no default.
		err := checkTargets(ctx, declared, update.Given(), held(update.Locale))
		if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
			maps.Copy(faults, invalid)
		} else if err != nil {
			return err
		}
	}
	if len(faults) > 0 {
		return faults
	}

	return nil
}
