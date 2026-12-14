package content

import (
	"fmt"
	"slices"
	"unicode/utf8"
)

const (
	maxTitleLength       = 255
	maxDescriptionLength = 2000
)

type seedMedia struct {
	ID          int64             `json:"id"`
	File        string            `json:"file"`
	Name        string            `json:"name"`
	Visibility  string            `json:"visibility"`
	Trashed     bool              `json:"trashed"`
	Focal       []int             `json:"focal"`
	Alt         map[string]string `json:"alt"`
	Title       map[string]string `json:"title"`
	Description map[string]string `json:"description"`
}

// SeedMedia is an item of the library to store, File being where its bytes are
// beside the seed.
type SeedMedia struct {
	ID          int64
	File        string
	Name        string
	Visibility  string
	Trashed     bool
	Focal       [2]int
	Alt         map[string]string
	Title       map[string]string
	Description map[string]string
}

func decodeSeedMedia(seeded []seedMedia, locales Locales) ([]SeedMedia, error) {
	ids := map[int64]bool{}
	items := make([]SeedMedia, len(seeded))
	for index, item := range seeded {
		if item.ID < 1 || ids[item.ID] {
			return nil, fmt.Errorf("media id %d is not a unique positive id", item.ID)
		}
		ids[item.ID] = true
		if item.Visibility != PublicItem && item.Visibility != RestrictedItem {
			return nil, fmt.Errorf("media %d is neither public nor restricted", item.ID)
		}
		focal := [2]int{50, 50}
		if item.Focal != nil {
			if len(item.Focal) != 2 || slices.Min(item.Focal) < 0 || slices.Max(item.Focal) > 100 {
				return nil, fmt.Errorf("media %d has a focal point that is not two percentages", item.ID)
			}
			focal = [2]int(item.Focal)
		}
		for _, texts := range []struct {
			byLocale map[string]string
			longest  int
		}{{item.Alt, maxDescriptionLength}, {item.Title, maxTitleLength}, {item.Description, maxDescriptionLength}} {
			for locale, text := range texts.byLocale {
				if !slices.Contains(locales, locale) || utf8.RuneCountInString(text) > texts.longest {
					return nil, fmt.Errorf("media %d has a text in no locale of the site, or too long a one", item.ID)
				}
			}
		}
		items[index] = SeedMedia{
			ID: item.ID, File: item.File, Name: item.Name, Visibility: item.Visibility, Trashed: item.Trashed,
			Focal: focal, Alt: item.Alt, Title: item.Title, Description: item.Description,
		}
	}

	return items, nil
}
