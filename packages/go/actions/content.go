package actions

import (
	"context"
	"fmt"
	"net/http"

	"go.laravel.com/db"
	"go.laravel.com/model"
	"go.laravel.com/web"

	"mainstay/content"
	"mainstay/models"
)

// LoadSeed replaces every type and entry with the seed's, ids and stamps as
// given, in one transaction.
func LoadSeed(ctx context.Context, seed content.Seed) error {
	return db.Transaction(ctx, func(ctx context.Context) error {
		if _, err := model.Query[models.Entry]().Delete(ctx); err != nil {
			return fmt.Errorf("clearing entries: %w", err)
		}
		if _, err := model.Query[models.Type]().Delete(ctx); err != nil {
			return fmt.Errorf("clearing types: %w", err)
		}

		for _, declared := range seed.Types {
			if err := storeSeedType(ctx, declared, seed.Entries[declared.Handle]); err != nil {
				return err
			}
		}

		return nil
	})
}

func storeSeedType(ctx context.Context, declared content.Type, entries []content.SeedEntry) error {
	stored := models.Type{Handle: declared.Handle, Label: declared.Label, Fields: db.NewJSON(declared.Fields)}
	if err := model.Create(ctx, &stored); err != nil {
		return fmt.Errorf("storing type %s: %w", declared.Handle, err)
	}

	for _, entry := range entries {
		stored := models.Entry{
			TypeHandle: declared.Handle,
			Number:     entry.ID,
			Fields:     db.NewJSON(entry.Fields),
			CreatedAt:  entry.CreatedAt,
			UpdatedAt:  entry.UpdatedAt,
		}
		if err := model.Create(ctx, &stored); err != nil {
			return fmt.Errorf("storing %s entry %d: %w", declared.Handle, entry.ID, err)
		}
	}

	return nil
}

// DeclaredTypes lists every type in declaration order.
func DeclaredTypes(ctx context.Context) ([]content.Type, error) {
	stored, err := model.Query[models.Type]().OrderBy("id").Get(ctx)
	if err != nil {
		return nil, err
	}

	declared := make([]content.Type, len(stored))
	for index, row := range stored {
		declared[index] = row.Declaration()
	}

	return declared, nil
}

// FindType answers 404 for a handle no type has.
func FindType(ctx context.Context, handle string) (content.Type, error) {
	if !content.IsHandle(handle) {
		return content.Type{}, web.Errorf(http.StatusNotFound, "There is no type %q.", handle)
	}

	stored, err := model.Query[models.Type]().WhereEq("handle", handle).First(ctx)
	if db.IsNotFound(err) {
		return content.Type{}, web.Errorf(http.StatusNotFound, "There is no type %q.", handle)
	}
	if err != nil {
		return content.Type{}, err
	}

	return stored.Declaration(), nil
}

// FindEntry answers 404 where the type has no entry with that id.
func FindEntry(ctx context.Context, declared content.Type, number int64) (models.Entry, error) {
	entry, err := entriesOf(declared).WhereEq("number", number).First(ctx)
	if db.IsNotFound(err) {
		return models.Entry{}, web.Errorf(http.StatusNotFound, "The type %s has no entry %d.", declared.Handle, number)
	}

	return entry, err
}

// EntriesPage returns one page of a type's entries in the listing's order, and
// how many entries the type has.
func EntriesPage(ctx context.Context, declared content.Type, listing content.Listing) ([]models.Entry, int, error) {
	total, err := entriesOf(declared).Count(ctx)
	if err != nil {
		return nil, 0, err
	}

	page := entriesOf(declared)
	for _, order := range declared.Orders(listing.Sort) {
		page = page.OrderByRaw(order.SQL, order.Args...)
	}
	entries, err := page.Limit(listing.PerPage).Offset(listing.Offset()).Get(ctx)

	return entries, total, err
}

func entriesOf(declared content.Type) *model.Builder[models.Entry] {
	return model.Query[models.Entry]().WhereEq("type_handle", declared.Handle)
}
