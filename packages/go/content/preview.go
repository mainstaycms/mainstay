package content

import (
	"maps"
	"time"
)

// Preview is what publishing a draft would make live in one locale: the entry
// to build a payload of, and what of that payload there is nothing to say for.
type Preview struct {
	Entry       Entry
	absent      []string
	unpublished bool
}

// Preview lays what the draft holds over what is live. shared is the live entry
// in any locale and localized the live one in the locale read, each nil where
// there is none. A value the declaration no longer takes reads as null.
func (t Type) Preview(held Held, locale string, shared, localized *Entry) Preview {
	preview := Preview{unpublished: shared == nil}
	if shared != nil {
		preview.Entry = *shared
	}
	if localized != nil {
		preview.Entry = *localized
	}
	// A locale the draft adds is not written, so it has no path.
	if localized == nil {
		preview.Entry.URI = nil
	}
	preview.Entry.Values = maps.Clone(preview.Entry.Values)
	if preview.Entry.Values == nil {
		preview.Entry.Values = map[string]any{}
	}

	holds := t.raw(held.Shared, false)
	maps.Copy(holds, t.raw(held.Locales[locale], true))
	for _, field := range t.AllFields() {
		raw, isHeld := holds[field.Name]
		switch {
		case isHeld:
			value, err := field.drafted(raw)
			if err != nil {
				value = nil
			}
			preview.Entry.Values[field.Name] = value
		case shared == nil || field.Localized && localized == nil:
			delete(preview.Entry.Values, field.Name)
			preview.absent = append(preview.absent, field.Name)
		}
	}

	return preview
}

// Trim takes out of the preview's payload what there is nothing to say for: the
// fields nothing is stored or held for, and the id and stamps of what is not
// published.
func (p Preview) Trim(payload Payload) Payload {
	for _, name := range p.absent {
		delete(payload, name)
	}
	if p.unpublished {
		delete(payload, "id")
		payload["createdAt"], payload["updatedAt"] = nil, nil
	}

	return payload
}

// DraftAnswer is a draft as the API serves it.
type DraftAnswer struct {
	ID        int64               `json:"id"`
	EntryID   *int64              `json:"entryId"`
	Entry     Payload             `json:"entry"`
	Fields    []string            `json:"fields"`
	Locales   map[string][]string `json:"locales"`
	UpdatedAt string              `json:"updatedAt"`
}

// Stamp is a moment as the API writes it.
func Stamp(moment time.Time) string {
	return formatMoment(moment)
}
