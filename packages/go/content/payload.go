package content

import "time"

// Entry is one stored entry as read in one locale. Values holds its fields by name: a string, int64,
// float64, bool, date.Date, time.Time, Ref or []Ref, and nil where nothing is
// stored, a list excepted, which is empty.
type Entry struct {
	ID        int64
	CreatedAt time.Time
	UpdatedAt time.Time
	Values    map[string]any
	// URI is the path in the locale read, nil for a type with no route.
	URI *string
}

// Payload is an entry as the API serves it.
type Payload map[string]any

// PayloadOf builds the served form of an entry or a global read in a locale: its
// envelope, then every field of the type, null where nothing is stored. A
// relation or terms field embeds the targets in embedded, which may be nil, and
// an image or file field shows the item library holds for the reader.
func (t Type) PayloadOf(locale string, entry Entry, embedded map[Ref]Payload, library Library) Payload {
	payload := Payload{
		"id":        entry.ID,
		"type":      t.Handle,
		"locale":    locale,
		"createdAt": formatMoment(entry.CreatedAt),
		"updatedAt": formatMoment(entry.UpdatedAt),
	}
	// Only an entry can be routed.
	if !t.IsGlobal() {
		payload["uri"] = entry.URI
	}

	for _, field := range t.AllFields() {
		payload[field.Name] = field.servedValue(entry.Values[field.Name], locale, embedded, library)
	}

	return payload
}

// servedValue is a field's value as a payload holds it, on an entry and in a
// block alike.
func (f Field) servedValue(value any, locale string, embedded map[Ref]Payload, library Library) any {
	if moment, isMoment := value.(time.Time); isMoment {
		return formatMoment(moment)
	}
	if f.HoldsRefs() {
		return f.served(value, embedded)
	}
	if f.IsMedia() {
		return f.mediaServed(value, locale, library)
	}
	if page, isPage := f.readPage(value).(*Page); isPage {
		return page.served(locale, embedded, library)
	}

	return value
}

func formatMoment(moment time.Time) string {
	return moment.UTC().Format(momentLayout)
}
