package content

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"reflect"
	"slices"
	"time"
)

// The seed is the fixture format every Mainstay app loads: locales, types, and
// entries by type handle with their ids and stamps fixed.
type seedFile struct {
	Locales Locales                `json:"locales"`
	Types   []Type                 `json:"types"`
	Entries map[string][]seedEntry `json:"entries"`
}

type seedEntry struct {
	ID           int64                                 `json:"id"`
	CreatedAt    time.Time                             `json:"createdAt"`
	UpdatedAt    time.Time                             `json:"updatedAt"`
	Fields       map[string]json.RawMessage            `json:"fields"`
	Translations map[string]map[string]json.RawMessage `json:"translations"`
}

// SeedEntry is an entry to store: Values holds its shared fields, and
// Translations the localized ones of each locale it is written in.
type SeedEntry struct {
	Entry
	Translations map[string]map[string]any
}

// ParseSeed reads the entries of a seed file, by type handle. The locales and
// types are declared in code, so the file's lists must be the declared ones,
// and every entry must be one its type accepts.
func ParseSeed(data []byte, locales Locales, declared Types) (map[string][]SeedEntry, error) {
	var seed seedFile
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(&seed); err != nil {
		return nil, fmt.Errorf("reading the seed: %w", err)
	}

	if !slices.Equal(seed.Locales, locales) {
		return nil, fmt.Errorf("seed locales %q, want %q", seed.Locales, locales)
	}
	if !reflect.DeepEqual(seed.Types, []Type(declared)) {
		return nil, fmt.Errorf("the seed's types are not the declared ones:\nseed     %+v\ndeclared %+v", seed.Types, declared)
	}

	entries := map[string][]SeedEntry{}
	for handle, seeded := range seed.Entries {
		contentType, known := declared.Find(handle)
		if !known {
			return nil, fmt.Errorf("seed has entries of undeclared type %s", handle)
		}

		decoded, err := decodeSeedEntries(contentType, locales, seeded)
		if err != nil {
			return nil, err
		}
		entries[handle] = decoded
	}

	return entries, nil
}

func decodeSeedEntries(declared Type, locales Locales, seeded []seedEntry) ([]SeedEntry, error) {
	ids := map[int64]bool{}
	entries := make([]SeedEntry, len(seeded))

	for index, entry := range seeded {
		if entry.ID < 1 || ids[entry.ID] {
			return nil, fmt.Errorf("type %s entry id %d is not a unique positive id", declared.Handle, entry.ID)
		}
		ids[entry.ID] = true

		decoded, err := decodeSeedEntry(declared, locales, entry)
		if err != nil {
			return nil, fmt.Errorf("entry %d: %w", entry.ID, err)
		}
		entries[index] = decoded
	}

	return entries, nil
}

func decodeSeedEntry(declared Type, locales Locales, seeded seedEntry) (SeedEntry, error) {
	shared, err := declared.DecodeValues(seeded.Fields, false)
	if err != nil {
		return SeedEntry{}, err
	}
	if len(seeded.Translations) == 0 {
		return SeedEntry{}, errors.New("is written in no locale")
	}

	translations := map[string]map[string]any{}
	for locale, fields := range seeded.Translations {
		if !slices.Contains(locales, locale) {
			return SeedEntry{}, fmt.Errorf("there is no locale %q", locale)
		}
		if translations[locale], err = declared.DecodeValues(fields, true); err != nil {
			return SeedEntry{}, fmt.Errorf("locale %s: %w", locale, err)
		}
	}

	return SeedEntry{
		Entry:        Entry{ID: seeded.ID, CreatedAt: seeded.CreatedAt, UpdatedAt: seeded.UpdatedAt, Values: shared},
		Translations: translations,
	}, nil
}
