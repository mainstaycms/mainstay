package migrations

import (
	"context"

	"go.laravel.com/schema"
)

func createTypesTable(ctx context.Context) error {
	return schema.Create(ctx, "types", func(table *schema.Blueprint) {
		table.ID()
		table.String("handle").Unique()
		table.String("label")
		table.JSONB("fields")
	})
}
