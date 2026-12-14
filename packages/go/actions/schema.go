package actions

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"

	"go.laravel.com/db"
	"go.laravel.com/schema"

	"mainstay/content"
	"mainstay/paths"
)

// Column kinds that are no field type.
const (
	primaryKey content.FieldType = "primary key"
	parentKey  content.FieldType = "parent key"
)

// What each database reports for the columns define creates.
var reportedTypes = map[db.Dialect]map[content.FieldType]string{
	db.Postgres: {
		primaryKey: "bigint", parentKey: "bigint",
		content.Text: "character varying(255)", content.Select: "character varying(255)", content.Textarea: "text",
		content.Integer: "bigint", content.Number: "double precision", content.Boolean: "boolean",
		content.Date: "date", content.Moment: "timestamp(6) without time zone",
	},
	db.MySQL: {
		primaryKey: "bigint unsigned", parentKey: "bigint unsigned",
		content.Text: "varchar(255)", content.Select: "varchar(255)", content.Textarea: "longtext",
		content.Integer: "bigint", content.Number: "double", content.Boolean: "tinyint(1)",
		content.Date: "date", content.Moment: "datetime(6)",
	},
	db.SQLite: {
		primaryKey: "integer", parentKey: "integer",
		content.Text: "varchar", content.Select: "varchar", content.Textarea: "text",
		content.Integer: "integer", content.Number: "double", content.Boolean: "tinyint(1)",
		content.Date: "date", content.Moment: "datetime",
	},
}

type column struct {
	name     string
	kind     content.FieldType
	nullable bool
	// addable says sync may add the column to a table that exists: it holds a
	// declared field or a mark every entry may lack.
	addable bool
	// unique says no two rows hold one value in it.
	unique bool
}

type table struct {
	name    string
	columns []column
	// parent is the table a locales table belongs to, and empty otherwise.
	parent string
}

// change is what one table lacks: all of itself, or some columns.
type change struct {
	table   table
	missing bool
	add     []column
}

// Sync creates the access, drafts, paths and media tables and what the declarations lack,
// builds the paths routed entries lack, and describes what it did. It drops no table
// or column. Where the database does not match a declaration it
// returns an error naming every difference, before changing anything.
func Sync(ctx context.Context, types content.Types) ([]string, error) {
	dialect := db.From(ctx).Dialect()
	if _, supported := reportedTypes[dialect]; !supported {
		return nil, errors.New("mainstay:sync supports PostgreSQL, MySQL and SQLite")
	}

	var done []string
	run := func(ctx context.Context) (err error) {
		done, err = syncTables(ctx, types)

		return err
	}

	var err error
	switch dialect {
	case db.Postgres:
		err = db.Transaction(ctx, run)
	case db.SQLite:
		// SQLite rebuilds a referenced table in a transaction only with the
		// foreign key checks off. They run before the commit...
		err = schema.WithoutForeignKeyConstraints(ctx, run)
	default:
		// MySQL commits each statement that changes a table, so a transaction
		// would take nothing back...
		err = run(ctx)
	}
	if err != nil {
		return nil, err
	}
	// After the commit, so each entry is held only while its own path is built.
	built, err := buildMissingPaths(ctx, types)
	if err != nil {
		return nil, fmt.Errorf("building paths: %w", err)
	}

	return append(done, built...), nil
}

func syncTables(ctx context.Context, types content.Types) ([]string, error) {
	changes, err := plan(ctx, types)
	if err != nil {
		return nil, err
	}

	done, err := createAccessTables(ctx)
	if err != nil {
		return nil, err
	}
	drafts, err := createDraftsTable(ctx)
	if err != nil {
		return nil, err
	}
	done = append(done, drafts...)
	pathsCreated, err := paths.CreateTable(ctx)
	if err != nil {
		return nil, err
	}
	done = append(done, pathsCreated...)
	mediaCreated, err := createMediaTable(ctx)
	if err != nil {
		return nil, err
	}
	done = append(done, mediaCreated...)
	for _, pending := range changes {
		if err := apply(ctx, pending); err != nil {
			return nil, fmt.Errorf("changing %s: %w", pending.table.name, err)
		}
		if pending.missing {
			done = append(done, "Created table "+pending.table.name)
			continue
		}
		for _, added := range pending.add {
			done = append(done, "Added column "+pending.table.name+"."+added.name)
		}
	}
	// Entries written before their type had a route, or before it lost one.
	if err := paths.DeleteUnrouted(ctx, types); err != nil {
		return nil, err
	}

	return done, nil
}

// tablesOf is the main table of a type and its locales sibling, the main one
// first, as the sibling refers to it.
func tablesOf(declared content.Type) []table {
	main := table{name: declared.Table(), columns: []column{{name: "id", kind: primaryKey}}}
	locales := table{
		name:   declared.LocalesTable(),
		parent: declared.Table(),
		columns: []column{
			{name: "id", kind: primaryKey},
			{name: "parent_id", kind: parentKey},
			{name: "locale", kind: content.Text},
		},
	}

	for _, field := range declared.AllFields() {
		holder := &main
		if field.Localized {
			holder = &locales
		}
		holder.columns = append(holder.columns, column{name: field.Column(), kind: columnKind(field), nullable: !field.Required, addable: true})
	}
	main.columns = append(main.columns,
		column{name: "created_at", kind: content.Moment},
		column{name: "updated_at", kind: content.Moment},
	)
	if declared.IsGlobal() {
		// Every write names the one site, so the table holds one record however
		// many first writes race.
		main.columns = append(main.columns, column{name: siteColumn, kind: parentKey, unique: true})

		return []table{main, locales}
	}
	main.columns = append(main.columns,
		// The account that created the entry, and when it was trashed. A row is
		// never deleted, so an id is never given twice.
		column{name: ownerColumn, kind: parentKey, nullable: true, addable: true},
		column{name: trashedColumn, kind: content.Moment, nullable: true, addable: true},
	)

	return []table{main, locales}
}

// columnKind is the field type whose column holds the field: a relation to one
// entry of one type is an id, and any other, a terms field or rich text, a JSON
// text. Rich text is not a JSON column: PostgreSQL's jsonb and MySQL's JSON
// reorder members and rewrite numbers, and each refuses a NUL or a depth that a
// document may hold.
func columnKind(field content.Field) content.FieldType {
	switch {
	case field.IsSingleID() || field.IsMedia():
		return content.Integer
	case field.HoldsRefs() || field.Type == content.RichText:
		return content.Textarea
	}

	return field.Type
}

// plan reads the database and changes nothing.
func plan(ctx context.Context, types content.Types) ([]change, error) {
	var changes []change
	var mismatches []string

	for _, declared := range types {
		tables := tablesOf(declared)
		live := make([]map[string]db.ColumnInfo, len(tables))
		for index, wanted := range tables {
			columns, err := liveColumns(ctx, wanted.name)
			if err != nil {
				return nil, err
			}
			live[index] = columns
		}

		for index, wanted := range tables {
			if live[index] == nil {
				changes = append(changes, change{table: wanted, missing: true})
				continue
			}

			add, differences, err := compare(ctx, wanted, live[index], live[1-index])
			if err != nil {
				return nil, err
			}
			mismatches = append(mismatches, differences...)
			if len(add) > 0 {
				changes = append(changes, change{table: wanted, add: add})
			}
		}
	}

	if len(mismatches) > 0 {
		return nil, fmt.Errorf("the database does not match the declared types, and nothing was changed:\n%s", strings.Join(mismatches, "\n"))
	}

	return changes, nil
}

// liveColumns is nil for a table that does not exist.
func liveColumns(ctx context.Context, name string) (map[string]db.ColumnInfo, error) {
	exists, err := schema.HasTable(ctx, name)
	if err != nil || !exists {
		return nil, err
	}

	columns, err := schema.Columns(ctx, name)
	if err != nil {
		return nil, err
	}
	byName := map[string]db.ColumnInfo{}
	for _, info := range columns {
		byName[info.Name] = info
	}

	return byName, nil
}

// compare returns the columns an existing table can be given, and what about it
// cannot be put right without losing or guessing at data.
func compare(ctx context.Context, wanted table, live, sibling map[string]db.ColumnInfo) ([]column, []string, error) {
	var add []column
	var mismatches []string

	rows, err := db.Table(wanted.name).Count(ctx)
	if err != nil {
		return nil, nil, err
	}

	types := reportedTypes[db.From(ctx).Dialect()]
	for _, declared := range wanted.columns {
		where := wanted.name + "." + declared.name
		found, exists := live[declared.name]
		_, inSibling := sibling[declared.name]

		switch {
		case exists:
			if !strings.EqualFold(found.Type, types[declared.kind]) || found.Nullable != declared.nullable {
				mismatches = append(mismatches, fmt.Sprintf("%s: %s in the database, declared %s", where,
					shape(strings.ToLower(found.Type), found.Nullable), shape(types[declared.kind], declared.nullable)))
			}
		case !declared.addable:
			mismatches = append(mismatches, where+": missing, so this is no content table")
		case inSibling:
			mismatches = append(mismatches, where+": the column is in the sibling table, so whether the field is localized has changed")
		case !declared.nullable && rows > 0:
			mismatches = append(mismatches, where+": required, and the table has rows with nothing to put in it")
		default:
			add = append(add, declared)
		}
	}

	if wanted.parent != "" {
		missing, err := missingKeys(ctx, wanted)
		if err != nil {
			return nil, nil, err
		}
		mismatches = append(mismatches, missing...)
	}
	for _, declared := range wanted.columns {
		if _, exists := live[declared.name]; !exists || !declared.unique {
			continue
		}
		unique, err := schema.HasUnique(ctx, wanted.name, declared.name)
		if err != nil {
			return nil, nil, err
		}
		if !unique {
			mismatches = append(mismatches, wanted.name+": no unique index on "+declared.name)
		}
	}

	return add, mismatches, nil
}

func shape(columnType string, nullable bool) string {
	if nullable {
		return columnType + " null"
	}

	return columnType + " not null"
}

// A locales table without its keys would let two rows claim one locale.
func missingKeys(ctx context.Context, locales table) ([]string, error) {
	var missing []string

	unique, err := schema.HasUnique(ctx, locales.name, "parent_id", "locale")
	if err != nil {
		return nil, err
	}
	if !unique {
		missing = append(missing, locales.name+": no unique index on (parent_id, locale)")
	}

	keys, err := schema.ForeignKeys(ctx, locales.name)
	if err != nil {
		return nil, err
	}
	if !slices.ContainsFunc(keys, func(key db.ForeignKeyInfo) bool {
		return key.ForeignTable == locales.parent && slices.Equal(key.Columns, []string{"parent_id"})
	}) {
		missing = append(missing, locales.name+": no foreign key from parent_id to "+locales.parent)
	}

	return missing, nil
}

func apply(ctx context.Context, pending change) error {
	if !pending.missing {
		return schema.Alter(ctx, pending.table.name, func(blueprint *schema.Blueprint) {
			for _, added := range pending.add {
				define(blueprint, added)
			}
		})
	}

	return schema.Create(ctx, pending.table.name, func(blueprint *schema.Blueprint) {
		for _, wanted := range pending.table.columns {
			define(blueprint, wanted)
		}
		for _, wanted := range pending.table.columns {
			if wanted.unique {
				blueprint.Unique(wanted.name).Name(pending.table.name + "_" + wanted.name + "_unique")
			}
		}
		if parent := pending.table.parent; parent != "" {
			blueprint.Unique("parent_id", "locale").Name(pending.table.name + "_unique")
			blueprint.Foreign("parent_id").References(parent, "id").Name(pending.table.name + "_parent")
		}
	})
}

func define(blueprint *schema.Blueprint, wanted column) {
	var defined *db.Column
	switch wanted.kind {
	case primaryKey:
		blueprint.ID()
		return
	case parentKey:
		defined = blueprint.ForeignID(wanted.name)
	case content.Textarea:
		defined = blueprint.LongText(wanted.name)
	case content.Integer:
		defined = blueprint.BigInteger(wanted.name)
	case content.Number:
		defined = blueprint.Double(wanted.name)
	case content.Boolean:
		defined = blueprint.Boolean(wanted.name)
	case content.Date:
		defined = blueprint.Date(wanted.name)
	case content.Moment:
		defined = blueprint.DateTime(wanted.name).Precision(6)
	default:
		defined = blueprint.String(wanted.name)
	}

	if wanted.nullable {
		defined.Nullable()
	}
}
