package content

import "fmt"

// Order is one ORDER BY expression with its bound values. Names reach SQL only
// as bound values or as columns this file writes, never as text.
type Order struct {
	SQL  string
	Args []any
}

// Orders turns a sort into ORDER BY expressions. Null sorts last whichever the
// direction, text follows the database's collation, and entries tied on every key
// stay in id order.
func (t Type) Orders(sort []SortKey) []Order {
	orders := make([]Order, 0, len(sort)+1)
	sortsByID := false

	for _, key := range sort {
		orders = append(orders, t.order(key))
		sortsByID = sortsByID || key.Name == IDKey
	}
	if !sortsByID {
		orders = append(orders, Order{SQL: "number asc"})
	}

	return orders
}

func (t Type) order(key SortKey) Order {
	direction := "asc"
	if key.Descending {
		direction = "desc"
	}

	switch key.Name {
	case IDKey:
		return Order{SQL: "number " + direction}
	case CreatedAtKey:
		return Order{SQL: "created_at " + direction}
	case UpdatedAtKey:
		return Order{SQL: "updated_at " + direction}
	}

	field, _ := t.Field(key.Name)

	return Order{SQL: fmt.Sprintf("%s %s nulls last", fieldExpression(field.Type), direction), Args: []any{key.Name}}
}

func fieldExpression(fieldType FieldType) string {
	switch fieldType {
	case Integer, Number:
		return "(fields ->> ?)::numeric"
	case Boolean:
		return "(fields ->> ?)::boolean"
	}

	return "(fields ->> ?)"
}
