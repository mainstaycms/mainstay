package content

import (
	"bytes"
	"encoding/json"
	"fmt"
	"reflect"
	"time"
)

// The seed is the fixture format every Mainstay app loads: types, and entries
// by type handle with their ids and stamps fixed.
type seedFile struct {
	Locale  string                 `json:"locale"`
	Types   []Type                 `json:"types"`
	Entries map[string][]seedEntry `json:"entries"`
}

type seedEntry struct {
	ID        int64                      `json:"id"`
	CreatedAt time.Time                  `json:"createdAt"`
	UpdatedAt time.Time                  `json:"updatedAt"`
	Fields    map[string]json.RawMessage `json:"fields"`
}

// ParseSeed reads the entries of a seed file, by type handle. The types are
// declared in code, so the file's type list must be the declared one, and every
// entry must be one its type accepts.
func ParseSeed(data []byte, declared Types) (map[string][]Entry, error) {
	var seed seedFile
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(&seed); err != nil {
		return nil, fmt.Errorf("reading the seed: %w", err)
	}

	if seed.Locale != DefaultLocale {
		return nil, fmt.Errorf("seed locale %q, want %q", seed.Locale, DefaultLocale)
	}
	if !reflect.DeepEqual(seed.Types, []Type(declared)) {
		return nil, fmt.Errorf("the seed's types are not the declared ones:\nseed     %+v\ndeclared %+v", seed.Types, declared)
	}

	entries := map[string][]Entry{}
	for handle, seeded := range seed.Entries {
		contentType, known := declared.Find(handle)
		if !known {
			return nil, fmt.Errorf("seed has entries of undeclared type %s", handle)
		}

		decoded, err := decodeSeedEntries(contentType, seeded)
		if err != nil {
			return nil, err
		}
		entries[handle] = decoded
	}

	return entries, nil
}

func decodeSeedEntries(declared Type, seeded []seedEntry) ([]Entry, error) {
	ids := map[int64]bool{}
	entries := make([]Entry, len(seeded))

	for index, entry := range seeded {
		if entry.ID < 1 || ids[entry.ID] {
			return nil, fmt.Errorf("type %s entry id %d is not a unique positive id", declared.Handle, entry.ID)
		}
		ids[entry.ID] = true

		values, err := declared.DecodeValues(entry.Fields)
		if err != nil {
			return nil, fmt.Errorf("entry %d: %w", entry.ID, err)
		}
		entries[index] = Entry{ID: entry.ID, CreatedAt: entry.CreatedAt, UpdatedAt: entry.UpdatedAt, Values: values}
	}

	return entries, nil
}
