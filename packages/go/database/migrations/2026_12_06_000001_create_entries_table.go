package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func createEntriesTable(ctx context.Context) error {
	return schema.Create(ctx, "entries", func(table *schema.Blueprint) {
		table.ID()
		table.String("type_handle")
		table.BigInteger("number")
		table.JSONB("fields")
		table.Timestamp("created_at")
		table.Timestamp("updated_at")

		table.Unique("type_handle", "number")
	})
}
