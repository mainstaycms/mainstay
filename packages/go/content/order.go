package content

// Order is one column of an ORDER BY. Its names come from the declaration,
// never from the request.
type Order struct {
	Table, Column string
	Descending    bool
	// Nullable columns sort their nulls last, whichever the direction.
	Nullable bool
}

const (
	idColumn        = "id"
	createdAtColumn = "created_at"
	updatedAtColumn = "updated_at"
)

// Orders turns a sort into the columns to order by. Entries tied on every key
// stay in id order.
func (t Type) Orders(sort []SortKey) []Order {
	orders := make([]Order, 0, len(sort)+1)
	sortsByID := false

	for _, key := range sort {
		orders = append(orders, t.order(key))
		sortsByID = sortsByID || key.Name == IDKey
	}
	if !sortsByID {
		orders = append(orders, Order{Table: t.Table(), Column: idColumn})
	}

	return orders
}

func (t Type) order(key SortKey) Order {
	order := Order{Table: t.Table(), Descending: key.Descending}

	switch key.Name {
	case IDKey:
		order.Column = idColumn
	case CreatedAtKey:
		order.Column = createdAtColumn
	case UpdatedAtKey:
		order.Column = updatedAtColumn
	default:
		field, _ := t.Field(key.Name)
		order.Table, order.Column, order.Nullable = t.TableOf(field), field.Column(), !field.Required
	}

	return order
}
