package content

import (
	"maps"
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
	// Record is every shared field of a global to write for the first time, each
	// as a create would store it, and nil for an entry and a global that is there.
	Record map[string]any
}

// Given is the fields the request names, shared and localized together.
func (u Update) Given() map[string]any {
	given := maps.Clone(u.Shared)
	maps.Copy(given, u.Localized)

	return given
}

// Adding says the update writes the entry in a locale for the first time.
func (u Update) Adding() bool {
	return u.Translation != nil
}

// Creating says the update writes a global that was never written.
func (u Update) Creating() bool {
	return u.Record != nil
}

// ParseUpdate reads the body of an update of an entry written in the locales
// writtenIn. Faults in values come back together as FieldErrors, those of the
// fields a new translation lacks included; any other error is about the body, its
// locale or its keys.
func (t Type) ParseUpdate(body []byte, locales Locales, writtenIn []string) (Update, error) {
	return t.parseWrite(body, locales, writtenIn, false)
}

// ParseGlobalWrite is ParseUpdate for a global, which is written in no locale
// until its first write, and then lacks every field it does not give.
func (t Type) ParseGlobalWrite(body []byte, locales Locales, writtenIn []string) (Update, error) {
	return t.parseWrite(body, locales, writtenIn, len(writtenIn) == 0)
}

func (t Type) parseWrite(body []byte, locales Locales, writtenIn []string, creating bool) (Update, error) {
	request, err := t.readRequest(body, locales)
	if err != nil {
		return Update{}, err
	}

	return t.write(request, writtenIn, creating)
}

// write is what a request writes to an entry or global written in the locales
// writtenIn, each value taken as a create takes it.
func (t Type) write(request request, writtenIn []string, creating bool) (Update, error) {
	update := Update{Locale: request.locale, Shared: map[string]any{}, Localized: map[string]any{}}
	adding := !slices.Contains(writtenIn, request.locale)
	if adding {
		update.Translation = map[string]any{}
	}
	if creating {
		update.Record = map[string]any{}
	}

	faults := FieldErrors{}
	for _, field := range t.AllFields() {
		raw, given := request.data[field.Name]
		addsTranslationField := adding && field.Localized
		createsRecordField := creating && !field.Localized
		if !given && !addsTranslationField && !createsRecordField {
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
		if addsTranslationField {
			update.Translation[field.Name] = value
		}
		if createsRecordField {
			update.Record[field.Name] = value
		}
	}
	if len(faults) > 0 {
		return Update{}, faults
	}

	return update, nil
}
