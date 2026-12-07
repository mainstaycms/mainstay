package content

import (
	"bytes"
	"encoding/json"
	"fmt"
	"time"
)

// Seed is the fixture format every Mainstay app loads: types, and entries by
// type handle with their ids and stamps fixed.
type Seed struct {
	Locale  string                 `json:"locale"`
	Types   []Type                 `json:"types"`
	Entries map[string][]SeedEntry `json:"entries"`
}

type SeedEntry struct {
	ID        int64     `json:"id"`
	CreatedAt time.Time `json:"createdAt"`
	UpdatedAt time.Time `json:"updatedAt"`
	Fields    Values    `json:"fields"`
}

// ParseSeed decodes a seed file and refuses one the content model would not
// store: a bad type, an entry for no type, an entry its type rejects.
func ParseSeed(data []byte) (Seed, error) {
	var seed Seed
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(&seed); err != nil {
		return Seed{}, fmt.Errorf("reading the seed: %w", err)
	}

	return seed, seed.validate()
}

func (s Seed) validate() error {
	if s.Locale != DefaultLocale {
		return fmt.Errorf("seed locale %q, want %q", s.Locale, DefaultLocale)
	}

	types := map[string]Type{}
	for _, declared := range s.Types {
		if err := declared.Validate(); err != nil {
			return err
		}
		if _, repeated := types[declared.Handle]; repeated {
			return fmt.Errorf("seed declares type %s twice", declared.Handle)
		}
		types[declared.Handle] = declared
	}

	for handle, entries := range s.Entries {
		declared, known := types[handle]
		if !known {
			return fmt.Errorf("seed has entries of undeclared type %s", handle)
		}
		if err := validateSeedEntries(declared, entries); err != nil {
			return err
		}
	}

	return nil
}

func validateSeedEntries(declared Type, entries []SeedEntry) error {
	ids := map[int64]bool{}
	for _, entry := range entries {
		if entry.ID < 1 || ids[entry.ID] {
			return fmt.Errorf("type %s entry id %d is not a unique positive id", declared.Handle, entry.ID)
		}
		ids[entry.ID] = true

		if err := declared.ValidateValues(entry.Fields); err != nil {
			return fmt.Errorf("entry %d: %w", entry.ID, err)
		}
	}

	return nil
}
