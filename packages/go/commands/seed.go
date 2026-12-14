package commands

import (
	"context"
	"os"
	"path/filepath"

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
	return "Replace every entry, media item, account and token with those of a seed file"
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
	// Media files are named beside the seed, and nothing outside its folder is
	// read for one.
	beside, err := os.OpenRoot(filepath.Dir(c.Args[0]))
	if err != nil {
		return err
	}
	defer beside.Close()
	if err := actions.LoadSeed(ctx, types, seed, beside.FS()); err != nil {
		return err
	}

	c.Successf("Seeded %d types.", len(types))

	return nil
}
