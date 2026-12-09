package content

import (
	"slices"
)

// Update is a change to an entry in one locale. Shared and Localized hold only
// the fields the request names, by name, as they are stored: nothing else is
// written.
type Update struct {
	Locale    string
	Shared    map[string]any
	Localized map[string]any
	// Translation is every localized field of the translation to add, each as a
	// create would store it, and nil where the entry is already written in Locale.
	Translation map[string]any
}

// Adding says the update writes the entry in a locale for the first time.
func (u Update) Adding() bool {
	return u.Translation != nil
}

// ParseUpdate reads the body of an update of an entry written in the locales
// writtenIn. Faults in values come back together as FieldErrors, those of the
// fields a new translation lacks included; any other error is about the body, its
// locale or its keys.
func (t Type) ParseUpdate(body []byte, locales Locales, writtenIn []string) (Update, error) {
	request, err := t.readRequest(body, locales)
	if err != nil {
		return Update{}, err
	}

	update := Update{Locale: request.locale, Shared: map[string]any{}, Localized: map[string]any{}}
	adding := !slices.Contains(writtenIn, request.locale)
	if adding {
		update.Translation = map[string]any{}
	}

	faults := FieldErrors{}
	for _, field := range t.FieldsWithTitle() {
		raw, given := request.data[field.Name]
		if !given && !(adding && field.Localized) {
			continue
		}
		value, err := field.created(raw)
		if err != nil {
			faults[field.Name] = []string{field.Name + " " + err.Error()}
			continue
		}
		switch {
		case given && field.Localized:
			update.Localized[field.Name] = value
		case given:
			update.Shared[field.Name] = value
		}
		if adding && field.Localized {
			update.Translation[field.Name] = value
		}
	}
	if len(faults) > 0 {
		return Update{}, faults
	}

	return update, nil
}
