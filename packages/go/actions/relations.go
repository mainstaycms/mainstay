package actions

import (
	"context"
	"encoding/json/v2"
	"fmt"
	"maps"
	"slices"
	"strings"

	"go.laravel.com/db"

	"mainstay/content"
)

// View is a type as a reader knows it, and false where they may not read it.
type View func(content.Type) (content.Type, bool)

// Reader is who payloads are built for.
type Reader struct {
	View View
	// SeesRestricted is a reader holding a token: without one a restricted item
	// is its id alone.
	SeesRestricted bool
	// Address is where the reader reaches a file of an item.
	Address func(item content.MediaItem, file string) string
}

// Payloads serves entries of a type as one reader sees them: declared is that
// reader's view of it, and their relations are followed depth levels. Each level
// takes one query per target type, however many references it holds, and one for
// its images and files.
func Payloads(ctx context.Context, types content.Types, reader Reader, declared content.Type, locale string, depth int, entries []content.Entry) ([]content.Payload, error) {
	level := []readOfType{readingBlocks(declared, entries)}
	embedded, err := embeddedTargets(ctx, types, reader, locale, depth, level)
	if err != nil {
		return nil, err
	}
	library, err := libraryOf(ctx, reader, level)
	if err != nil {
		return nil, err
	}

	payloads := make([]content.Payload, len(entries))
	for index, entry := range entries {
		payloads[index] = declared.PayloadOf(locale, entry, embedded, library)
	}

	return payloads, nil
}

// readOfType is entries of one type, as the reader's view of it read them.
type readOfType struct {
	declared content.Type
	entries  []content.Entry
}

// readingBlocks reads the blocks of a level's entries, ahead of what they name.
func readingBlocks(declared content.Type, entries []content.Entry) readOfType {
	for _, entry := range entries {
		declared.ReadBlocks(entry)
	}

	return readOfType{declared, entries}
}

// embeddedTargets is the payload of every target the level names that the reader
// may embed: its type theirs to read, itself not trashed and written in the
// locale. What a field outside the reader's view names is never looked at.
func embeddedTargets(ctx context.Context, types content.Types, reader Reader, locale string, depth int, level []readOfType) (map[content.Ref]content.Payload, error) {
	if depth == 0 {
		return nil, nil
	}
	named := namedTargets(level)

	var next []readOfType
	for _, target := range types {
		ids := named[target.Handle]
		seen, mayRead := reader.View(target)
		if len(ids) == 0 || !mayRead {
			continue
		}
		entries, err := readEntries(ctx, seen, locale, whereIDIn(ctx, entriesOf(seen, locale), seen.Table()+".id", ids))
		if err != nil {
			return nil, fmt.Errorf("reading %s targets: %w", target.Handle, err)
		}
		next = append(next, readingBlocks(seen, entries))
	}
	if len(next) == 0 {
		return nil, nil
	}

	deeper, err := embeddedTargets(ctx, types, reader, locale, depth-1, next)
	if err != nil {
		return nil, err
	}
	library, err := libraryOf(ctx, reader, next)
	if err != nil {
		return nil, err
	}
	embedded := map[content.Ref]content.Payload{}
	for _, read := range next {
		for _, entry := range read.entries {
			embedded[content.Ref{Type: read.declared.Handle, ID: entry.ID}] = read.declared.PayloadOf(locale, entry, deeper, library)
		}
	}

	return embedded, nil
}

// namedTargets is the ids the relations of the entries name, once each, by type.
func namedTargets(level []readOfType) map[string][]int64 {
	named := map[content.Ref]bool{}
	for _, read := range level {
		for _, field := range read.declared.AllFields() {
			for _, entry := range read.entries {
				for pointing, value := range field.Pointers(entry.Values[field.Name]) {
					if !pointing.HoldsRefs() {
						continue
					}
					for _, ref := range content.Refs(value) {
						if slices.Contains(pointing.Targets(), ref.Type) {
							named[ref] = true
						}
					}
				}
			}
		}
	}

	return idsByType(maps.Keys(named))
}

func idsByType(refs func(func(content.Ref) bool)) map[string][]int64 {
	ids := map[string][]int64{}
	for ref := range refs {
		ids[ref.Type] = append(ids[ref.Type], ref.ID)
	}

	return ids
}

// A list of ids is one bound parameter, read as a table by the database: a list
// is as long as a body allows, and each database caps a statement's parameters.
var idsOfJSON = map[db.Dialect]string{
	db.Postgres: "select value::bigint from json_array_elements_text(?::json)",
	db.MySQL:    "select ids.id from json_table(?, '$[*]' columns (id bigint path '$')) as ids",
	db.SQLite:   "select value from json_each(?)",
}

func whereIDIn(ctx context.Context, query *db.Query, column string, ids []int64) *db.Query {
	dialect := db.From(ctx).Dialect()

	return query.WhereRaw(dialect.Quote(column)+" in ("+idsOfJSON[dialect]+")", jsonList(ids))
}

// jsonList is ids, which are integers and so always encode, as one parameter.
func jsonList[T any](ids []T) string {
	list, err := json.Marshal(ids)
	if err != nil {
		panic(fmt.Sprintf("actions: encoding ids: %v", err))
	}

	return string(list)
}

// Whether a list column names one of the ids a subquery selects. MySQL gets no
// json_table over the column: it makes EXISTS a join, which reads the table
// before a row is there, and fails.
var heldIn = map[db.Dialect]string{
	db.Postgres: "exists (select 1 from json_array_elements(%s::json) as held where (held.value->>'id')::bigint in (%s))",
	db.MySQL:    "json_overlaps(json_extract(%s, '$[*].id'), (select json_arrayagg(live.id) from (%s) as live))",
	db.SQLite:   "exists (select 1 from json_each(%s) as held where json_extract(held.value, '$.id') in (%s))",
}

// whereHoldsTerm keeps the entries whose list names one of the ids as a term that
// is not trashed.
// ponytail: reads every entry's list; a table of (term, entry) rows if listing by
// a term gets slow.
func whereHoldsTerm(ctx context.Context, query *db.Query, column string, condition content.Condition) *db.Query {
	dialect := db.From(ctx).Dialect()
	terms := content.Type{Handle: condition.Taxonomy}.Table()
	live := "select id from " + dialect.Quote(terms) + " where " + dialect.Quote(trashedColumn) + " is null and id in (" + idsOfJSON[dialect] + ")"
	return query.WhereRaw(fmt.Sprintf(heldIn[dialect], dialect.Quote(column), live), jsonList(condition.Values))
}

// heldBy is what a field holds where a write lands, nil for nothing.
type heldBy func(content.Field) (any, error)

// heldItem is an item as a field holds it: what a field takes is part of it, so
// one an image field holds is new to a file field.
type heldItem struct {
	takes content.FieldType
	// The extensions a file field takes.
	accept string
	id     int64
}

type namedItem struct {
	heldItem
	field content.Field
}

// pointedAt is the targets and items a field's value names.
func pointedAt(field content.Field, value any) ([]content.Ref, []namedItem) {
	var refs []content.Ref
	var items []namedItem
	for pointing, value := range field.Pointers(value) {
		refs = append(refs, content.Refs(value)...)
		if id, held := value.(int64); held && pointing.IsMedia() {
			items = append(items, namedItem{heldItem{pointing.Type, strings.Join(pointing.Accept, ","), id}, pointing})
		}
	}

	return refs, items
}

// checkTargets refuses, by field, a write naming a target that is not there: no
// entry of its type, or a trashed one, and no item of the library the field
// takes. A reference or an item held returns for its field is kept without a
// look, for a content wherever in it. A content of blocks that the write leaves
// out is refused where the stored one has one id on two blocks. It runs in the
// write's transaction and locks no target, so a target trashed meanwhile leaves
// what a trash just after the write would.
func checkTargets(ctx context.Context, declared content.Type, written map[string]any, held heldBy) error {
	faults := content.FieldErrors{}
	added := map[string][]content.Ref{}
	var all []content.Ref
	var items []addedItem
	for _, field := range declared.AllFields() {
		value, given := written[field.Name]
		if !given {
			if !field.HoldsBlocks() {
				continue
			}
			kept, err := held(field)
			if err != nil {
				return fmt.Errorf("reading what %s holds: %w", field.Name, err)
			}
			if field.RepeatsAnID(kept) {
				faults[field.Name] = []string{field.Name + " holds two blocks with one id"}
			}
			continue
		}

		refs, named := pointedAt(field, value)
		if len(refs) == 0 && len(named) == 0 {
			continue
		}
		kept, err := held(field)
		if err != nil {
			return fmt.Errorf("reading what %s holds: %w", field.Name, err)
		}
		keptRefs, keptItems := pointedAt(field, kept)
		isKept, holdsItem := map[content.Ref]bool{}, map[heldItem]bool{}
		for _, ref := range keptRefs {
			isKept[ref] = true
		}
		for _, item := range keptItems {
			holdsItem[item.heldItem] = true
		}
		for _, ref := range refs {
			if !isKept[ref] {
				added[field.Name] = append(added[field.Name], ref)
				all = append(all, ref)
			}
		}
		for _, item := range named {
			if !holdsItem[item.heldItem] {
				items = append(items, addedItem{field.Name, item.field, item.id})
			}
		}
	}

	if err := checkItems(ctx, items, faults); err != nil {
		return err
	}
	there, err := targetsThere(ctx, idsByType(slices.Values(all)))
	if err != nil {
		return err
	}

	for name, refs := range added {
		if index := slices.IndexFunc(refs, func(ref content.Ref) bool { return !there[ref] }); index >= 0 {
			faults[name] = []string{fmt.Sprintf("%s names %s %d, which is not there", name, refs[index].Type, refs[index].ID)}
		}
	}
	if len(faults) > 0 {
		return faults
	}

	return nil
}

// targetsThere is which of the ids, by type, are entries that are not trashed,
// in any locale.
func targetsThere(ctx context.Context, ids map[string][]int64) (map[content.Ref]bool, error) {
	there := map[content.Ref]bool{}
	for _, handle := range slices.Sorted(maps.Keys(ids)) {
		table := content.Type{Handle: handle}.Table()
		found, err := whereIDIn(ctx, db.Table(table).WhereNull(trashedColumn), table+".id", ids[handle]).Pluck[int64](ctx, "id")
		if err != nil {
			return nil, fmt.Errorf("looking for %s targets: %w", handle, err)
		}
		for _, id := range found {
			there[content.Ref{Type: handle, ID: id}] = true
		}
	}

	return there, nil
}

// nothingHeld is what a write holds where nothing is stored yet.
func nothingHeld(content.Field) (any, error) {
	return nil, nil
}

// storedValues is what each relation, image and file field of a stored entry or
// global holds, a localized one that of the locale, which may not be written yet.
func storedValues(ctx context.Context, declared content.Type, id int64, locale string) heldBy {
	return func(field content.Field) (any, error) {
		query := db.Table(declared.Table()).Where("id", "=", id)
		if field.Localized {
			query = translationOf(declared.LocalesTable(), id, locale)
		}
		column, err := columnHeld(ctx, query, field)
		if err != nil || column == nil {
			return nil, err
		}
		return field.FromColumn(column)
	}
}

// columnHeld is the field's column in the one row of the query, and nil where
// there is no row or it holds null.
func columnHeld(ctx context.Context, query *db.Query, field content.Field) (any, error) {
	if field.IsSingleID() || field.IsMedia() {
		ids, err := query.Pluck[*int64](ctx, field.Column())
		if err != nil || len(ids) == 0 || ids[0] == nil {
			return nil, err
		}

		return *ids[0], nil
	}
	texts, err := query.Pluck[*string](ctx, field.Column())
	if err != nil || len(texts) == 0 || texts[0] == nil {
		return nil, err
	}

	return *texts[0], nil
}
