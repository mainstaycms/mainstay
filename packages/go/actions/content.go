// Package actions reads and writes content in the database.
package actions

import (
	"context"
	"fmt"
	"net/http"
	"reflect"
	"strconv"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/web"

	"mainstay/content"
)

// LoadSeed replaces every entry of the declared types with the seed's, ids and
// stamps as given, in one transaction.
func LoadSeed(ctx context.Context, types content.Types, entries map[string][]content.Entry) error {
	return db.Transaction(ctx, func(ctx context.Context) error {
		for _, declared := range types {
			if err := replaceEntries(ctx, declared, entries[declared.Handle]); err != nil {
				return fmt.Errorf("seeding %s: %w", declared.Handle, err)
			}
		}

		return nil
	})
}

func replaceEntries(ctx context.Context, declared content.Type, entries []content.Entry) error {
	for _, table := range []string{declared.LocalesTable(), declared.Table()} {
		if _, err := db.Table(table).Delete(ctx); err != nil {
			return err
		}
	}

	for _, entry := range entries {
		shared := db.Values{"id": entry.ID, "created_at": entry.CreatedAt, "updated_at": entry.UpdatedAt}
		localized := db.Values{"parent_id": entry.ID, "locale": content.DefaultLocale}
		for _, field := range declared.FieldsWithTitle() {
			row := shared
			if field.Localized {
				row = localized
			}
			row[field.Column()] = entry.Values[field.Name]
		}

		if err := db.Table(declared.Table()).Insert(ctx, shared); err != nil {
			return fmt.Errorf("entry %d: %w", entry.ID, err)
		}
		if err := db.Table(declared.LocalesTable()).Insert(ctx, localized); err != nil {
			return fmt.Errorf("entry %d: %w", entry.ID, err)
		}
	}

	return nil
}

// FindEntry answers 404 where the type has no entry with that id.
func FindEntry(ctx context.Context, declared content.Type, id int64) (content.Entry, error) {
	entries, err := readEntries(ctx, declared, entriesOf(declared).Where(declared.Table()+".id", "=", id))
	if err != nil {
		return content.Entry{}, err
	}
	if len(entries) == 0 {
		return content.Entry{}, web.Errorf(http.StatusNotFound, "The type %s has no entry %d.", declared.Handle, id)
	}

	return entries[0], nil
}

// EntriesPage returns one page of a type's entries in the listing's order, and
// how many entries the type has.
func EntriesPage(ctx context.Context, declared content.Type, listing content.Listing) ([]content.Entry, int, error) {
	total, err := entriesOf(declared).Count(ctx)
	if err != nil {
		return nil, 0, err
	}

	page := entriesOf(declared)
	for _, order := range declared.Orders(listing.Sort) {
		page = orderBy(page, db.From(ctx).Dialect(), order)
	}
	entries, err := readEntries(ctx, declared, page.Limit(listing.PerPage).Offset(listing.Offset()))

	return entries, total, err
}

// The databases disagree on where null sorts, and MySQL has no "nulls last",
// so whether the value is null is ordered by first.
func orderBy(query *db.Query, dialect db.Dialect, order content.Order) *db.Query {
	column := dialect.Quote(order.Table + "." + order.Column)
	if order.Nullable {
		query = query.OrderByRaw(column + " is null")
	}
	if order.Descending {
		return query.OrderByRaw(column + " desc")
	}

	return query.OrderByRaw(column + " asc")
}

func entriesOf(declared content.Type) *db.Query {
	table, locales := declared.Table(), declared.LocalesTable()

	return db.Table(table).
		Join(locales, locales+".parent_id", "=", table+".id").
		Where(locales+".locale", "=", content.DefaultLocale)
}

// readEntries scans into a struct built from the declaration, so the framework
// reads each column as its Go type on every database.
func readEntries(ctx context.Context, declared content.Type, query *db.Query) ([]content.Entry, error) {
	fields := declared.FieldsWithTitle()
	table := declared.Table()

	columns := []string{table + ".id", table + ".created_at", table + ".updated_at"}
	row := []reflect.StructField{
		{Name: "ID", Type: reflect.TypeFor[int64](), Tag: `db:"id"`},
		{Name: "CreatedAt", Type: reflect.TypeFor[time.Time](), Tag: `db:"created_at"`},
		{Name: "UpdatedAt", Type: reflect.TypeFor[time.Time](), Tag: `db:"updated_at"`},
	}
	envelope := len(row)
	for index, field := range fields {
		columns = append(columns, declared.TableOf(field)+"."+field.Column())
		row = append(row, reflect.StructField{
			Name: "Field" + strconv.Itoa(index),
			Type: scanType(field.Type),
			Tag:  reflect.StructTag(`db:"` + field.Column() + `"`),
		})
	}

	rows := reflect.New(reflect.SliceOf(reflect.StructOf(row)))
	if err := query.Select(columns...).GetInto(ctx, rows.Interface()); err != nil {
		return nil, err
	}

	entries := make([]content.Entry, rows.Elem().Len())
	for position := range entries {
		scanned := rows.Elem().Index(position)
		entries[position] = content.Entry{
			ID:        scanned.Field(0).Int(),
			CreatedAt: scanned.Field(1).Interface().(time.Time),
			UpdatedAt: scanned.Field(2).Interface().(time.Time),
			Values:    map[string]any{},
		}
		for index, field := range fields {
			if value := scanned.Field(envelope + index); !value.IsNil() {
				entries[position].Values[field.Name] = value.Elem().Interface()
			}
		}
	}

	return entries, nil
}

// scanType is a pointer for every field, so a null reads as nil.
func scanType(fieldType content.FieldType) reflect.Type {
	switch fieldType {
	case content.Integer:
		return reflect.TypeFor[*int64]()
	case content.Number:
		return reflect.TypeFor[*float64]()
	case content.Boolean:
		return reflect.TypeFor[*bool]()
	case content.Date:
		return reflect.TypeFor[*date.Date]()
	case content.Moment:
		return reflect.TypeFor[*time.Time]()
	}

	return reflect.TypeFor[*string]()
}
