package models

import (
	"go.laravel.com/db"

	"mainstay/content"
)

type Type struct {
	ID     int64                    `json:"-"`
	Handle string                   `json:"handle"`
	Label  string                   `json:"label"`
	Fields db.JSON[[]content.Field] `json:"fields"`
}

func (t Type) Declaration() content.Type {
	return content.Type{Handle: t.Handle, Label: t.Label, Fields: t.Fields.V}
}
