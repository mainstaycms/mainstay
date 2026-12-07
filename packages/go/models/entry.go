package models

import (
	"time"

	"go.laravel.com/db"

	"mainstay/content"
)

// Entry keeps every type's entries in one table. Number is the id the API
// serves, unique within a type; ID is the table's own key.
type Entry struct {
	ID         int64                   `json:"-"`
	TypeHandle string                  `json:"-"`
	Number     int64                   `json:"-"`
	Fields     db.JSON[content.Values] `json:"-"`
	CreatedAt  time.Time               `json:"-"`
	UpdatedAt  time.Time               `json:"-"`
}

func (e Entry) Payload(declared content.Type) content.Payload {
	return declared.PayloadOf(e.Number, e.CreatedAt, e.UpdatedAt, e.Fields.V)
}
