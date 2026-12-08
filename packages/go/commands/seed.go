package commands

import (
	"context"
	"os"

	laravel "go.laravel.com"
	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
)

// Seed loads the entries, accounts and tokens of a seed file in the contract's
// format.
type Seed struct{}

func (*Seed) Name() string { return "mainstay:seed" }
func (*Seed) Description() string {
	return "Replace every entry, account and token with those of a seed file"
}

func (*Seed) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "file", Description: "Path of the seed JSON file", Required: true}}
}

func (*Seed) Run(ctx context.Context, c *console.Console) error {
	data, err := os.ReadFile(c.Args[0])
	if err != nil {
		return err
	}

	types := services.From(ctx).Types
	seed, err := content.ParseSeed(data, services.From(ctx).Locales, types)
	if err != nil {
		return err
	}
	if err := actions.LoadSeed(ctx, types, seed); err != nil {
		return err
	}

	c.Successf("Seeded %d types.", len(types))

	return nil
}
