package content

import (
	"errors"
	"fmt"
	"math"
	"regexp"
	"strconv"
	"strings"
)

const (
	DefaultPerPage = 15
	MostPerPage    = 100
)

var wholeNumber = regexp.MustCompile(`^-?[0-9]+$`)

// Names a sort or where key may carry besides a type's own fields.
const (
	IDKey        = "id"
	CreatedAtKey = "createdAt"
	UpdatedAtKey = "updatedAt"
)

type SortKey struct {
	Name       string
	Descending bool
}

type Listing struct {
	Page    int
	PerPage int
	Sort    []SortKey
	Where   []Condition
}

// ParseListing reads the raw page, perPage, sort and where query values. An empty
// value is a value not given. Anything malformed is an error the caller
// answers with 422.
func (t Type) ParseListing(page, perPage, sort, where string) (Listing, error) {
	listing := Listing{}
	var err error

	if listing.Page, err = parseWholeNumber("page", page, 1, 1, 0); err != nil {
		return Listing{}, err
	}
	if listing.PerPage, err = parseWholeNumber("perPage", perPage, DefaultPerPage, 1, MostPerPage); err != nil {
		return Listing{}, err
	}
	if listing.Sort, err = t.parseSort(sort); err != nil {
		return Listing{}, err
	}
	if listing.Where, err = t.parseWhere(where); err != nil {
		return Listing{}, err
	}

	return listing, nil
}

// parseWholeNumber enforces the lowest value, and the highest when it is not 0.
func parseWholeNumber(name, raw string, fallback, lowest, highest int) (int, error) {
	if raw == "" {
		return fallback, nil
	}
	if !wholeNumber.MatchString(raw) {
		return 0, fmt.Errorf("%s must be a whole number", name)
	}

	number, err := strconv.Atoi(raw)
	if err != nil || number < lowest || (highest != 0 && number > highest) {
		return 0, fmt.Errorf("%s is out of range", name)
	}

	return number, nil
}

func (t Type) parseSort(raw string) ([]SortKey, error) {
	var keys []SortKey
	named := map[string]bool{}

	for _, part := range strings.Split(raw, ",") {
		part = strings.TrimSpace(part)
		if part == "" {
			continue
		}

		key := SortKey{Name: strings.TrimPrefix(part, "-"), Descending: strings.HasPrefix(part, "-")}
		if field, declared := t.Field(key.Name); !t.isKey(key.Name) || declared && (field.HoldsRefs() || field.IsMedia() || field.Type == RichText) {
			return nil, fmt.Errorf("cannot sort by %q", key.Name)
		}
		if named[key.Name] {
			return nil, errors.New("sort names " + key.Name + " twice")
		}
		named[key.Name] = true
		keys = append(keys, key)
	}

	return keys, nil
}

// isKey says name is a stamp or a field, which a sort or a where may name.
func (t Type) isKey(name string) bool {
	if name == IDKey || name == CreatedAtKey || name == UpdatedAtKey {
		return true
	}
	_, declared := t.Field(name)

	return declared
}

// Meta is the pagination block of a listing.
type Meta struct {
	Page     int `json:"page"`
	PerPage  int `json:"perPage"`
	Total    int `json:"total"`
	LastPage int `json:"lastPage"`
}

func (l Listing) Meta(total int) Meta {
	lastPage := max(1, (total+l.PerPage-1)/l.PerPage)

	return Meta{Page: l.Page, PerPage: l.PerPage, Total: total, LastPage: lastPage}
}

// Offset saturates instead of overflowing, so a huge page skips every row and
// yields an empty page.
func (l Listing) Offset() int {
	if l.Page-1 > math.MaxInt/l.PerPage {
		return math.MaxInt
	}

	return (l.Page - 1) * l.PerPage
}
