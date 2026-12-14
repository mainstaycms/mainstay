// Package actions reads and writes content in the database.
package actions

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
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
	"mainstay/paths"
)

// LoadSeed replaces every entry of the declared types, and every media item, role,
// account and token, deletes every draft, with the seed's, ids and stamps of entries as given, in one
// transaction. files holds what the seed's media name.
func LoadSeed(ctx context.Context, types content.Types, seed content.Seed, files fs.FS) error {
	media, err := storeSeedMedia(ctx, types, seed.Media, files)
	if err != nil {
		return err
	}

	return db.Transaction(ctx, func(ctx context.Context) error {
		if err := replaceMedia(ctx, media); err != nil {
			return fmt.Errorf("seeding media: %w", err)
		}
		for _, declared := range types {
			if err := replaceEntries(ctx, declared, seed.Entries[declared.Handle]); err != nil {
				return fmt.Errorf("seeding %s: %w", declared.Handle, err)
			}
		}
		// A draft left behind would lie over whichever entry the seed gives its id.
		if _, err := db.Table(draftsTable).Delete(ctx); err != nil {
			return fmt.Errorf("deleting drafts: %w", err)
		}
		if err := paths.DeleteAll(ctx); err != nil {
			return fmt.Errorf("deleting paths: %w", err)
		}
		if err := replaceAccess(ctx, seed); err != nil {
			return fmt.Errorf("seeding access: %w", err)
		}
		if _, err := buildMissingPaths(ctx, types); err != nil {
			return fmt.Errorf("building paths: %w", err)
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
	if len(entries) == 0 {
		return nil
	}

	return advanceIDs(ctx, declared.Table())
}

// PostgreSQL's sequence does not move for an id that is given, so a later
// create would repeat a seeded one.
func advanceIDs(ctx context.Context, table string) error {
	dialect := db.From(ctx).Dialect()
	if dialect != db.Postgres {
		return nil
	}
	_, err := db.Exec(ctx, "select setval(pg_get_serial_sequence(?, 'id'), max(id)) from "+dialect.Quote(table), table)

	return err
}

func insertEntry(ctx context.Context, declared content.Type, entry content.SeedEntry) error {
	shared := columnsOf(declared, entry.Values, false)
	shared["id"], shared["created_at"], shared["updated_at"] = entry.ID, entry.CreatedAt, entry.UpdatedAt
	if err := db.Table(declared.Table()).Insert(ctx, shared); err != nil {
		return err
	}

	for _, locale := range slices.Sorted(maps.Keys(entry.Translations)) {
		if err := insertTranslation(ctx, declared, entry.ID, locale, entry.Translations[locale]); err != nil {
			return fmt.Errorf("locale %s: %w", locale, err)
		}
	}

	return nil
}

func insertTranslation(ctx context.Context, declared content.Type, id int64, locale string, values map[string]any) error {
	localized := columnsOf(declared, values, true)
	localized["parent_id"], localized["locale"] = id, locale

	return db.Table(declared.LocalesTable()).Insert(ctx, localized)
}

// columnsOf is the field columns of one of a type's two tables, filled from
// values by field name.
func columnsOf(declared content.Type, values map[string]any, localized bool) db.Values {
	columns := db.Values{}
	for _, field := range declared.AllFields() {
		if field.Localized == localized {
			columns[field.Column()] = field.ColumnValue(values[field.Name])
		}
	}

	return columns
}

// The columns of an entry's main table that no field has.
const (
	ownerColumn   = "owner_id"
	trashedColumn = "deleted_at"
)

// writeAttempts is how often a write is run again where the database cancels it
// for a deadlock or a lock it could not wait for. SQLite takes one writer at a
// time and waits five seconds for its turn, which long lists written side by side
// outlast: this waits a minute. A first write of a global that loses a race may
// be cancelled as a deadlock by a database that locks more than the row, and is
// then simply made again.
// ponytail: a write queued longer is a 500; a queue in the app if that is reached.
const writeAttempts = 12

func writeTime(ctx context.Context) time.Time {
	return date.Now(ctx).UTC().Truncate(time.Second)
}

// CreateEntry stores a new entry of an account written in one locale, both of
// its rows or neither, and returns it as it reads back. A target that is not
// there is refused as content.FieldErrors.
func CreateEntry(ctx context.Context, declared content.Type, create content.Create, ownerID int64) (content.Entry, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (content.Entry, error) {
		if err := checkTargets(ctx, declared, create.Values, nothingHeld); err != nil {
			return content.Entry{}, err
		}

		now := writeTime(ctx)
		shared := columnsOf(declared, create.Values, false)
		shared["created_at"], shared["updated_at"], shared[ownerColumn] = now, now, ownerID

		id, err := db.Table(declared.Table()).InsertGetID(ctx, shared)
		if err != nil {
			return content.Entry{}, fmt.Errorf("creating a %s: %w", declared.Handle, err)
		}
		if err := insertTranslation(ctx, declared, id, create.Locale, create.Values); err != nil {
			return content.Entry{}, fmt.Errorf("creating a %s in %s: %w", declared.Handle, create.Locale, err)
		}
		if err := settlePaths(ctx, declared, id, everyLocale); err != nil {
			return content.Entry{}, err
		}

		return FindEntry(ctx, declared, create.Locale, id)
	})
}

// EntryRecord is what who may write an entry depends on: its owner, none for a
// seeded one, and the locales it is written in.
type EntryRecord struct {
	Owner     *int64
	WrittenIn []string
}

// FindEntryRecord answers 404 where the type has no entry with that id, or one
// that is trashed.
func FindEntryRecord(ctx context.Context, declared content.Type, id int64) (EntryRecord, error) {
	table, locales := declared.Table(), declared.LocalesTable()

	var rows []struct {
		Owner  *int64 `db:"owner_id"`
		Locale string `db:"locale"`
	}
	err := db.Table(table).
		Join(locales, locales+".parent_id", "=", table+".id").
		Where(table+".id", "=", id).
		WhereNull(table+"."+trashedColumn).
		Select(table+"."+ownerColumn, locales+".locale").
		GetInto(ctx, &rows)
	if err != nil {
		return EntryRecord{}, err
	}
	if len(rows) == 0 {
		return EntryRecord{}, notFound(declared, id)
	}

	record := EntryRecord{Owner: rows[0].Owner}
	for _, row := range rows {
		record.WrittenIn = append(record.WrittenIn, row.Locale)
	}

	return record, nil
}

func notFound(declared content.Type, id int64) error {
	return web.Errorf(http.StatusNotFound, "The type %s has no entry %d.", declared.Handle, id)
}

// EntryNotWrittenIn is the 404 for an entry read or written in a locale it is not
// written in.
func EntryNotWrittenIn(declared content.Type, id int64, locale string) error {
	return web.Errorf(http.StatusNotFound, "The type %s has no entry %d in %s.", declared.Handle, id, locale)
}

// UpdateEntry writes the fields an update names, and the translation it adds,
// all or nothing, and returns the entry as it reads back in the update's
// locale. Only the named columns are written, never a row read earlier, so
// requests that name other fields of one entry all keep theirs. Every writer of
// an entry first takes its row, so they queue in one order and cannot deadlock,
// and an entry trashed meanwhile is a 404 that revives nothing. A target the
// entry does not hold yet and that is not there is content.FieldErrors.
func UpdateEntry(ctx context.Context, declared content.Type, id int64, update content.Update) (content.Entry, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (content.Entry, error) {
		if err := takeEntry(ctx, declared, id); err != nil {
			return content.Entry{}, err
		}
		// What the entry holds is read with its row held, so no other writer
		// changes it before this one commits.
		if err := checkTargets(ctx, declared, update.Given(), storedValues(ctx, declared, id, update.Locale)); err != nil {
			return content.Entry{}, err
		}
		if err := writeEntry(ctx, declared, id, update); err != nil {
			return content.Entry{}, err
		}
		if err := settlePaths(ctx, declared, id, pathsOwed(declared, update)); err != nil {
			return content.Entry{}, err
		}

		return FindEntry(ctx, declared, update.Locale, id)
	})
}

// takeEntry takes the entry's row, and answers 404 where it is not there or is
// trashed.
func takeEntry(ctx context.Context, declared content.Type, id int64) error {
	touched, err := notTrashed(declared, id).Update(ctx, db.Values{"updated_at": writeTime(ctx)})
	if err != nil {
		return fmt.Errorf("taking a %s: %w", declared.Handle, err)
	}
	if touched == 0 {
		return notFound(declared, id)
	}

	return nil
}

// writeEntry writes what the updates name to an entry whose row is held, the
// shared fields being the first's.
func writeEntry(ctx context.Context, declared content.Type, id int64, updates ...content.Update) error {
	// The stamp is read with the row held: a writer that waited for it would
	// otherwise commit after one whose clock was read later, and the entry's
	// updatedAt would go back.
	shared := givenColumns(declared, updates[0].Shared)
	shared["updated_at"] = writeTime(ctx)
	if _, err := notTrashed(declared, id).Update(ctx, shared); err != nil {
		return fmt.Errorf("updating the fields of a %s: %w", declared.Handle, err)
	}
	for _, update := range updates {
		if err := writeTranslation(ctx, declared, id, update); err != nil {
			return fmt.Errorf("updating a %s in %s: %w", declared.Handle, update.Locale, err)
		}
	}

	return nil
}

func notTrashed(declared content.Type, id int64) *db.Query {
	return db.Table(declared.Table()).Where("id", "=", id).WhereNull(trashedColumn)
}

// givenColumns is the columns of the fields in values, and only those.
func givenColumns(declared content.Type, values map[string]any) db.Values {
	columns := db.Values{}
	for name, value := range values {
		field, _ := declared.Field(name)
		columns[field.Column()] = field.ColumnValue(value)
	}

	return columns
}

// writeTranslation adds the translation or updates the one there. The row of the
// entry is held, so a request adding what another added first finds it and
// updates it instead.
func writeTranslation(ctx context.Context, declared content.Type, id int64, update content.Update) error {
	locales := declared.LocalesTable()
	if update.Adding() {
		row := givenColumns(declared, update.Translation)
		row["parent_id"], row["locale"] = id, update.Locale
		added, err := db.Table(locales).InsertOrIgnore(ctx, row)
		if err != nil || added > 0 {
			return err
		}
		// An ignored insert says a row was there, and the ignoring also hides a
		// refusal that was not that.
		there, err := translationOf(locales, id, update.Locale).Count(ctx)
		if err != nil {
			return err
		}
		if there != 1 {
			return errors.New("the translation was neither added nor there")
		}
	}
	if len(update.Localized) == 0 {
		return nil
	}
	_, err := translationOf(locales, id, update.Locale).Update(ctx, givenColumns(declared, update.Localized))

	return err
}

func translationOf(locales string, id int64, locale string) *db.Query {
	return db.Table(locales).Where("parent_id", "=", id).Where("locale", "=", locale)
}

// TrashEntry marks the entry trashed in every locale, and answers 404 where it
// is not there or another request trashed it first. The row stays, so its id is
// never given to another entry.
func TrashEntry(ctx context.Context, declared content.Type, id int64) error {
	trashed, err := db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (int64, error) {
		trashed, err := notTrashed(declared, id).Update(ctx, db.Values{trashedColumn: writeTime(ctx)})
		if err != nil || trashed == 0 {
			return trashed, err
		}

		return trashed, paths.Forget(ctx, declared.Handle, id)
	})
	if err != nil {
		return fmt.Errorf("trashing a %s: %w", declared.Handle, err)
	}
	if trashed == 0 {
		return notFound(declared, id)
	}

	return nil
}

// FindEntry answers 404 where the type has no entry with that id written in the
// locale.
func FindEntry(ctx context.Context, declared content.Type, locale string, id int64) (content.Entry, error) {
	entries, err := readEntries(ctx, declared, locale, entriesOf(declared, locale).Where(declared.Table()+".id", "=", id))
	if err != nil {
		return content.Entry{}, err
	}
	if len(entries) == 0 {
		return content.Entry{}, EntryNotWrittenIn(declared, id, locale)
	}

	return entries[0], nil
}

// EntriesPage returns one page of the entries that meet the listing's
// conditions, in its order, and how many meet them, both of those written in the
// locale.
func EntriesPage(ctx context.Context, declared content.Type, locale string, listing content.Listing) ([]content.Entry, int, error) {
	matching := filtered(ctx, entriesOf(declared, locale), listing.Where)
	total, err := matching.Count(ctx)
	if err != nil {
		return nil, 0, err
	}

	page := matching
	for _, order := range declared.Orders(listing.Sort) {
		page = orderBy(page, db.From(ctx).Dialect(), order)
	}
	entries, err := readEntries(ctx, declared, locale, page.Limit(listing.PerPage).Offset(listing.Offset()))

	return entries, total, err
}

func filtered(ctx context.Context, query *db.Query, conditions []content.Condition) *db.Query {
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
		case content.Holds:
			query = whereHoldsTerm(ctx, query, column, condition)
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

	written := db.Table(table).
		Join(locales, locales+".parent_id", "=", table+".id").
		Where(locales+".locale", "=", locale)
	if declared.IsGlobal() {
		return written
	}

	return written.WhereNull(table + "." + trashedColumn)
}

// readEntries scans into a struct built from the declaration, so the framework
// reads each column as its Go type on every database.
func readEntries(ctx context.Context, declared content.Type, locale string, query *db.Query) ([]content.Entry, error) {
	fields := declared.AllFields()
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
			Type: scanType(field),
			Tag:  reflect.StructTag(`db:"` + field.Column() + `"`),
		})
	}

	routed := !declared.Route.IsZero()
	if routed {
		query = withURI(declared, locale, query)
		columns = append(columns, paths.Table+".path as "+uriColumn)
		row = append(row, reflect.StructField{Name: "URI", Type: reflect.TypeFor[*string](), Tag: `db:"` + uriColumn + `"`})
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
			var column any
			if value := scanned.Field(envelope + index); !value.IsNil() {
				column = value.Elem().Interface()
			}
			value, err := field.FromColumn(column)
			if err != nil {
				return nil, fmt.Errorf("reading %s %d field %s: %w", declared.Handle, entries[position].ID, field.Name, err)
			}
			if value != nil {
				entries[position].Values[field.Name] = value
			}
		}
		if routed {
			entries[position].URI = scanned.Field(envelope + len(fields)).Interface().(*string)
		}
	}

	return entries, nil
}

// uriColumn names the path beside the fields, apart from any field's column.
const uriColumn = "mainstay_uri"

// withURI joins each entry's path in the locale, so it is read in the same
// statement, and of the same moment, as the fields: a path read on its own could
// already belong to a newer slug.
func withURI(declared content.Type, locale string, query *db.Query) *db.Query {
	return query.LeftJoinOn(paths.Table, func(on *db.Query) *db.Query {
		return on.WhereColumn(paths.Table+".entry_id", "=", declared.Table()+".id").
			Where(paths.Table+".type", "=", declared.Handle).
			Where(paths.Table+".locale", "=", locale)
	})
}

// scanType is a pointer for every field, so a null reads as nil.
func scanType(field content.Field) reflect.Type {
	if field.IsSingleID() || field.IsMedia() {
		return reflect.TypeFor[*int64]()
	}
	switch field.Type {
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
