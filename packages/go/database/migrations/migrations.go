package migrations

import "go.laravel.com/db"

var All = []db.Migration{
	{Name: "2026_12_06_000000_create_types_table", Run: createTypesTable},
	{Name: "2026_12_06_000001_create_entries_table", Run: createEntriesTable},
}
