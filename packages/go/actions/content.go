// Package actions reads and writes content in the database.
package actions

import (
	"context"
	"fmt"
	"maps"
	"net/http"
	"reflect"
	"slices"
	"strconv"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/web"

	"mainstay/content"
)

// LoadSeed replaces every entry of the declared types, and every role, account
// and token, with the seed's, ids and stamps of entries as given, in one
// transaction.
func LoadSeed(ctx context.Context, types content.Types, seed content.Seed) error {
	return db.Transaction(ctx, func(ctx context.Context) error {
		for _, declared := range types {
			if err := replaceEntries(ctx, declared, seed.Entries[declared.Handle]); err != nil {
				return fmt.Errorf("seeding %s: %w", declared.Handle, err)
			}
		}
		if err := replaceAccess(ctx, seed); err != nil {
			return fmt.Errorf("seeding access: %w", err)
		}

		return nil
	})
}

func replaceEntries(ctx context.Context, declared content.Type, entries []content.SeedEntry) error {
	for _, table := range []string{declared.LocalesTable(), declared.Table()} {
		if _, err := db.Table(table).Delete(ctx); err != nil {
			return err
		}
	}

	for _, entry := range entries {
		if err := insertEntry(ctx, declared, entry); err != nil {
			return fmt.Errorf("entry %d: %w", entry.ID, err)
		}
	}

	return nil
}

func insertEntry(ctx context.Context, declared content.Type, entry content.SeedEntry) error {
	shared := db.Values{"id": entry.ID, "created_at": entry.CreatedAt, "updated_at": entry.UpdatedAt}
	for _, field := range declared.FieldsWithTitle() {
		if !field.Localized {
			shared[field.Column()] = entry.Values[field.Name]
		}
	}
	if err := db.Table(declared.Table()).Insert(ctx, shared); err != nil {
		return err
	}

	for _, locale := range slices.Sorted(maps.Keys(entry.Translations)) {
		localized := db.Values{"parent_id": entry.ID, "locale": locale}
		for _, field := range declared.FieldsWithTitle() {
			if field.Localized {
				localized[field.Column()] = entry.Translations[locale][field.Name]
			}
		}
		if err := db.Table(declared.LocalesTable()).Insert(ctx, localized); err != nil {
			return fmt.Errorf("locale %s: %w", locale, err)
		}
	}

	return nil
}

// FindEntry answers 404 where the type has no entry with that id written in the
// locale.
func FindEntry(ctx context.Context, declared content.Type, locale string, id int64) (content.Entry, error) {
	entries, err := readEntries(ctx, declared, entriesOf(declared, locale).Where(declared.Table()+".id", "=", id))
	if err != nil {
		return content.Entry{}, err
	}
	if len(entries) == 0 {
		return content.Entry{}, web.Errorf(http.StatusNotFound, "The type %s has no entry %d in %s.", declared.Handle, id, locale)
	}

	return entries[0], nil
}

// EntriesPage returns one page of the entries that meet the listing's
// conditions, in its order, and how many meet them, both of those written in the
// locale.
func EntriesPage(ctx context.Context, declared content.Type, locale string, listing content.Listing) ([]content.Entry, int, error) {
	matching := filtered(entriesOf(declared, locale), listing.Where)
	total, err := matching.Count(ctx)
	if err != nil {
		return nil, 0, err
	}

	page := matching
	for _, order := range declared.Orders(listing.Sort) {
		page = orderBy(page, db.From(ctx).Dialect(), order)
	}
	entries, err := readEntries(ctx, declared, page.Limit(listing.PerPage).Offset(listing.Offset()))

	return entries, total, err
}

func filtered(query *db.Query, conditions []content.Condition) *db.Query {
	for _, condition := range conditions {
		column := condition.Table + "." + condition.Column
		switch condition.Operator {
		case content.IsNull:
			query = query.WhereNull(column)
		case content.IsNotNull:
			query = query.WhereNotNull(column)
		case content.NotIn:
			query = query.WhereNotIn(column, condition.Values)
		case content.In:
			query = whereIn(query, column, condition)
		default:
			query = query.Where(column, string(condition.Operator), condition.Values[0])
		}
	}

	return query
}

func whereIn(query *db.Query, column string, condition content.Condition) *db.Query {
	if !condition.OrNull {
		return query.WhereIn(column, condition.Values)
	}

	return query.WhereGroup(func(either *db.Query) *db.Query {
		return either.WhereIn(column, condition.Values).OrWhere(column, "=", nil)
	})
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

func entriesOf(declared content.Type, locale string) *db.Query {
	table, locales := declared.Table(), declared.LocalesTable()

	return db.Table(table).
		Join(locales, locales+".parent_id", "=", table+".id").
		Where(locales+".locale", "=", locale)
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
