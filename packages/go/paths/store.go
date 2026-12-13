package paths

import (
	"context"
	"fmt"

	"go.laravel.com/db"
	"go.laravel.com/schema"

	"mainstay/content"
)

// Table holds one path of one entry in one locale a row. Its unique indexes are
// what decides which of two writes racing for a path takes it.
const Table = "mainstay_paths"

// CreateTable creates the table where it is missing, and describes what it did.
func CreateTable(ctx context.Context) ([]string, error) {
	exists, err := schema.HasTable(ctx, Table)
	if err != nil || exists {
		return nil, err
	}
	err = schema.Create(ctx, Table, func(table *schema.Blueprint) {
		table.ID()
		table.String("type")
		table.ForeignID("entry_id")
		table.String("locale")
		table.String("path")
		table.Unique("locale", "path").Name(Table + "_path_unique")
		table.Unique("type", "entry_id", "locale").Name(Table + "_entry_unique")
	})
	if err != nil {
		return nil, fmt.Errorf("creating %s: %w", Table, err)
	}

	return []string{"Created table " + Table}, nil
}

// Written is an entry as a write leaves it in one locale.
type Written struct {
	Locale string
	Values map[string]any
	// Held is the path the entry answered to before the write.
	Held *string
	// Required refuses the write where the locale cannot have its path, which
	// is otherwise left unbuilt.
	Required bool
}

// Settle gives an entry the path of each locale written, changing only those that
// moved. It runs in the write's transaction with the entry's row held. A path
// that cannot be had is content.FieldErrors, never suffixed or moved.
func Settle(ctx context.Context, addresses Addresses, declared content.Type, id int64, written []Written) error {
	for _, one := range written {
		if !one.Required {
			if _, err := Offer(ctx, addresses, declared, id, one.Locale, one.Values); err != nil {
				return err
			}
			continue
		}
		path, ok := servable(addresses, declared, one.Locale, one.Values)
		if !ok {
			return refusal(declared, "The path this builds is not one a path can be, or something else answers it.")
		}
		var err error
		switch {
		case one.Held == nil:
			err = db.Table(Table).Insert(ctx, row(declared, id, one.Locale, path))
		case *one.Held != path:
			_, err = db.Table(Table).Where("type", "=", declared.Handle).Where("entry_id", "=", id).
				Where("locale", "=", one.Locale).Update(ctx, db.Values{"path": path})
		}
		// Returned at once: PostgreSQL has abandoned the transaction.
		if db.IsUniqueViolation(err) {
			return refusal(declared, "The path this builds is already taken.")
		}
		if err != nil {
			return fmt.Errorf("writing the %s path of %s %d: %w", one.Locale, declared.Handle, id, err)
		}
	}

	return nil
}

// Offer gives an entry that holds no path in the locale the one it would have,
// and says whether it could. A path that is taken is skipped without an error,
// so the transaction stays usable.
func Offer(ctx context.Context, addresses Addresses, declared content.Type, id int64, locale string, values map[string]any) (bool, error) {
	path, ok := servable(addresses, declared, locale, values)
	if !ok {
		return false, nil
	}
	added, err := db.Table(Table).InsertOrIgnore(ctx, row(declared, id, locale, path))
	if err != nil {
		return false, fmt.Errorf("adding the %s path of %s %d: %w", locale, declared.Handle, id, err)
	}

	return added > 0, nil
}

func servable(addresses Addresses, declared content.Type, locale string, values map[string]any) (string, bool) {
	path, ok := declared.Route.Path(locale, values)

	return path, ok && len(path) <= content.MaxPathLength && !addresses.Shadows(locale, path)
}

func row(declared content.Type, id int64, locale, path string) db.Values {
	return db.Values{"type": declared.Handle, "entry_id": id, "locale": locale, "path": path}
}

// refusal blames every field the patterns name, or the path itself for a route
// that names none.
func refusal(declared content.Type, message string) content.FieldErrors {
	names := declared.Route.Placeholders()
	if len(names) == 0 {
		names = []string{"uri"}
	}
	faults := content.FieldErrors{}
	for _, name := range names {
		faults[name] = []string{message}
	}

	return faults
}

// Forget gives back every path of an entry. The rows are deleted by their id:
// on MySQL a delete by entry locks the gaps around them, where others insert.
func Forget(ctx context.Context, handle string, id int64) error {
	ids, err := db.Table(Table).Where("type", "=", handle).Where("entry_id", "=", id).Pluck[int64](ctx, "id")
	if err != nil || len(ids) == 0 {
		return err
	}
	_, err = db.Table(Table).WhereIn("id", ids).Delete(ctx)

	return err
}

// DeleteAll empties the table.
func DeleteAll(ctx context.Context) error {
	_, err := db.Table(Table).Delete(ctx)

	return err
}

// DeleteUnrouted gives back the paths of types that no longer declare a route,
// which would otherwise keep them from others.
func DeleteUnrouted(ctx context.Context, types content.Types) error {
	held, err := db.Table(Table).Distinct().Pluck[string](ctx, "type")
	if err != nil {
		return err
	}
	for _, handle := range held {
		if declared, found := types.Find(handle); found && !declared.Route.IsZero() {
			continue
		}
		if _, err := db.Table(Table).Where("type", "=", handle).Delete(ctx); err != nil {
			return err
		}
	}

	return nil
}

// Of is the paths of a type's entries in a locale.
func Of(handle, locale string) *db.Query {
	return db.Table(Table).Where("type", "=", handle).Where("locale", "=", locale)
}

// Lookup is the entry at a path in a locale, matched exactly. A text that is no
// path is not asked of the database, whose collation may fold one into another.
func Lookup(ctx context.Context, locale, path string) (handle string, id int64, found bool, err error) {
	if !content.IsPath(path) {
		return "", 0, false, nil
	}
	var rows []struct {
		Type string `db:"type"`
		ID   int64  `db:"entry_id"`
	}
	err = db.Table(Table).Where("locale", "=", locale).Where("path", "=", path).Select("type", "entry_id").GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return "", 0, false, err
	}

	return rows[0].Type, rows[0].ID, true, nil
}
