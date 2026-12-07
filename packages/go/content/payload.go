package content

import "time"

const (
	// Entries are served in this one locale, until locales are a slice.
	DefaultLocale = "en"
)

// Payload is an entry as the API serves it.
type Payload map[string]any

// PayloadOf builds the served form of an entry: its envelope, then every field
// of the type, null where nothing is stored.
func (t Type) PayloadOf(number int64, createdAt, updatedAt time.Time, values Values) Payload {
	payload := Payload{
		"id":        number,
		"type":      t.Handle,
		"locale":    DefaultLocale,
		"uri":       nil,
		"createdAt": createdAt.UTC().Format(momentLayout),
		"updatedAt": updatedAt.UTC().Format(momentLayout),
	}

	for _, field := range t.FieldsWithTitle() {
		if raw, stored := values[field.Name]; stored {
			payload[field.Name] = raw
		} else {
			payload[field.Name] = nil
		}
	}

	return payload
}
