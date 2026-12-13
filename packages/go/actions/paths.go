package actions

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"go.laravel.com/db"

	"mainstay/content"
	"mainstay/paths"
	"mainstay/services"
)

// owed says whether a locale must end a write holding a path, or else be refused.
type owed func(written paths.Written) bool

func everyLocale(paths.Written) bool { return true }

// pathsOwed is what updates owe an entry that may predate its type's route: a
// path wherever it holds one, in a locale added, and where the write names a
// field the locale's path is built from. Elsewhere a path that cannot be had is
// left unbuilt, or two such locales could never be put right one at a time.
func pathsOwed(declared content.Type, updates ...content.Update) owed {
	return func(written paths.Written) bool {
		if written.Held != nil {
			return true
		}
		names := declared.Route.PlaceholdersOf(written.Locale)

		return slices.ContainsFunc(updates, func(update content.Update) bool {
			return update.Locale == written.Locale && update.Adding() ||
				slices.ContainsFunc(names, func(name string) bool {
					_, shared := update.Shared[name]
					_, localized := update.Localized[name]

					return shared || localized && update.Locale == written.Locale
				})
		})
	}
}

// settlePaths builds the path of every locale the entry is written in, inside the
// write's transaction and with the entry's row held. One it cannot have is
// content.FieldErrors.
func settlePaths(ctx context.Context, declared content.Type, id int64, required owed) error {
	if declared.Route.IsZero() {
		return nil
	}
	var written []paths.Written
	for _, locale := range services.From(ctx).Locales {
		entries, err := readEntries(ctx, declared, locale, entriesOf(declared, locale).Where(declared.Table()+".id", "=", id))
		if err != nil {
			return err
		}
		if len(entries) == 0 {
			continue
		}
		one := paths.Written{Locale: locale, Values: entries[0].Values, Held: entries[0].URI}
		one.Required = required(one)
		written = append(written, one)
	}

	return paths.Settle(ctx, services.From(ctx).Addresses, declared, id, written)
}

// buildMissingPaths gives a path to every entry of a routed type that lacks one
// in a locale it is written in, the lowest id first, and describes the ones it
// could not: a value that is no path segment, or a path that is taken, too long
// or answered by something else. It first gives back the paths of entries that
// were trashed, or are gone, while an earlier sync built them.
// ponytail: reads every entry of each routed type; page through them when a sync
// is too slow or large for that.
func buildMissingPaths(ctx context.Context, types content.Types) ([]string, error) {
	var done []string
	for _, declared := range types {
		if declared.Route.IsZero() {
			continue
		}
		if err := forgetPathsOfTheTrashed(ctx, declared); err != nil {
			return nil, err
		}
		for _, locale := range services.From(ctx).Locales {
			query := entriesOf(declared, locale).OrderBy(declared.Table() + ".id")
			entries, err := readEntries(ctx, declared, locale, query)
			if err != nil {
				return nil, err
			}
			built, unbuilt := 0, []string{}
			for _, entry := range entries {
				if entry.URI != nil {
					continue
				}
				outcome, err := buildMissingPath(ctx, declared, locale, entry.ID)
				if err != nil {
					return nil, err
				}
				switch outcome {
				case pathBuilt:
					built++
				case pathUnbuilt:
					unbuilt = append(unbuilt, fmt.Sprint(entry.ID))
				}
			}
			if built > 0 {
				done = append(done, fmt.Sprintf("Built %d paths of %s in %s", built, declared.Handle, locale))
			}
			if len(unbuilt) > 0 {
				done = append(done, fmt.Sprintf("No path in %s for %s %s: a value that is no path segment, or a path that is taken, too long or answered by something else",
					locale, declared.Handle, strings.Join(unbuilt, ", ")))
			}
		}
	}

	return done, nil
}

type missingPath int

const (
	pathBuilt missingPath = iota
	pathUnbuilt
	// Trashed, or given a path by a write, since the entries were read.
	pathNoLongerMissing
)

// buildMissingPath offers an entry its path in a locale with its row held, as a
// write would, so a trash waits for it and then gives the path back, or goes
// first and leaves nothing to build for.
func buildMissingPath(ctx context.Context, declared content.Type, locale string, id int64) (missingPath, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (missingPath, error) {
		live, err := notTrashed(declared, id).LockForUpdate().Pluck[int64](ctx, "id")
		if err != nil || len(live) == 0 {
			return pathNoLongerMissing, err
		}
		entries, err := readEntries(ctx, declared, locale, entriesOf(declared, locale).Where(declared.Table()+".id", "=", id))
		if err != nil || len(entries) == 0 || entries[0].URI != nil {
			return pathNoLongerMissing, err
		}
		has, err := paths.Offer(ctx, services.From(ctx).Addresses, declared, id, locale, entries[0].Values)
		if err != nil || !has {
			return pathUnbuilt, err
		}

		return pathBuilt, nil
	})
}

// forgetPathsOfTheTrashed deletes, by their ids, the paths whose entry is
// trashed or gone, which no write would ever give back.
func forgetPathsOfTheTrashed(ctx context.Context, declared content.Type) error {
	table := declared.Table()
	ids, err := db.Table(paths.Table).
		LeftJoin(table, table+".id", "=", paths.Table+".entry_id").
		Where(paths.Table+".type", "=", declared.Handle).
		WhereGroup(func(stale *db.Query) *db.Query {
			return stale.WhereNull(table + ".id").OrWhereGroup(func(trashed *db.Query) *db.Query {
				return trashed.WhereNotNull(table + "." + trashedColumn)
			})
		}).
		Pluck[int64](ctx, paths.Table+".id")
	if err != nil || len(ids) == 0 {
		return err
	}
	_, err = db.Table(paths.Table).WhereIn("id", ids).Delete(ctx)

	return err
}
