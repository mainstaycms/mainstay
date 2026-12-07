package commands

import (
	"context"
	"os"

	laravel "go.laravel.com"
	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/content"
)

// Seed loads a seed file in the contract's format, replacing the content.
type Seed struct{}

func (*Seed) Name() string        { return "mainstay:seed" }
func (*Seed) Description() string { return "Replace every type and entry with those of a seed file" }

func (*Seed) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "file", Description: "Path of the seed JSON file", Required: true}}
}

func (*Seed) Run(ctx context.Context, c *console.Console) error {
	data, err := os.ReadFile(c.Args[0])
	if err != nil {
		return err
	}

	seed, err := content.ParseSeed(data)
	if err != nil {
		return err
	}
	if err := actions.LoadSeed(ctx, seed); err != nil {
		return err
	}

	c.Successf("Seeded %d types.", len(seed.Types))

	return nil
}
