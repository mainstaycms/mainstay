package content

import "time"

// Entry is one stored entry as read in one locale. Values holds its fields by name: a string, int64,
// float64, bool, date.Date or time.Time, and nil where nothing is stored.
type Entry struct {
	ID        int64
	CreatedAt time.Time
	UpdatedAt time.Time
	Values    map[string]any
}

// Payload is an entry as the API serves it.
type Payload map[string]any

// PayloadOf builds the served form of an entry or a global read in a locale: its
// envelope, then every field of the type, null where nothing is stored.
func (t Type) PayloadOf(locale string, entry Entry) Payload {
	payload := Payload{
		"id":        entry.ID,
		"type":      t.Handle,
		"locale":    locale,
		"createdAt": formatMoment(entry.CreatedAt),
		"updatedAt": formatMoment(entry.UpdatedAt),
	}
	// Only an entry can be routed.
	if !t.IsGlobal() {
		payload["uri"] = nil
	}

	for _, field := range t.AllFields() {
		value := entry.Values[field.Name]
		if moment, isMoment := value.(time.Time); isMoment {
			value = formatMoment(moment)
		}
		payload[field.Name] = value
	}

	return payload
}

func formatMoment(moment time.Time) string {
	return moment.UTC().Format(momentLayout)
}
