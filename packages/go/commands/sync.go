package commands

import (
	"context"
	"fmt"

	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/services"
)

// Sync brings the database up to the declared content types.
type Sync struct{}

func (*Sync) Name() string { return "mainstay:sync" }
func (*Sync) Description() string {
	return "Create the tables and columns the content types lack, and the image copies their sizes lack"
}

func (*Sync) Run(ctx context.Context, c *console.Console) error {
	done, err := actions.Sync(ctx, services.From(ctx).Types)
	if err != nil {
		return err
	}

	for _, line := range done {
		c.Info(line)
	}
	copies, err := actions.WriteMissingCopies(ctx, services.From(ctx).Types)
	if err != nil {
		return err
	}
	if copies > 0 {
		c.Info(fmt.Sprintf("Wrote %d image copies", copies))
	}
	c.Successf("The database matches the content types.")

	return nil
}
