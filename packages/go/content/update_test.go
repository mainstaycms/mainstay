package content_test

import (
	"reflect"
	"testing"

	"mainstay/content"
)

type Moods struct {
	Motto *string `json:"motto" cms:"localized" default:"hello"`
	Rank  *int64  `json:"rank"`
}

func TestAnUpdateAddingATranslationFillsWhatItLeavesOutAsACreateDoes(t *testing.T) {
	moods := content.MustDeclare[Moods](content.Options{Plural: "moods"})
	locales := content.NewLocales("en", "nl")

	update, err := moods.ParseUpdate([]byte(`{"data":{"title":" Een ","rank":3},"locale":"nl"}`), locales, []string{"en"})
	if err != nil {
		t.Fatal(err)
	}

	if want := map[string]any{"rank": int64(3)}; !reflect.DeepEqual(update.Shared, want) {
		t.Errorf("shared %v, want %v", update.Shared, want)
	}
	if want := map[string]any{"title": "Een"}; !reflect.DeepEqual(update.Localized, want) {
		t.Errorf("localized %v, want %v", update.Localized, want)
	}
	if want := map[string]any{"title": "Een", "content": nil, "motto": "hello"}; !reflect.DeepEqual(update.Translation, want) {
		t.Errorf("translation %v, want %v", update.Translation, want)
	}
}

func TestAnUpdateOfATranslationThereIsKeepsWhatItLeavesOutAndNeedsNoTitle(t *testing.T) {
	moods := content.MustDeclare[Moods](content.Options{Plural: "moods"})

	update, err := moods.ParseUpdate([]byte(`{"data":{"motto":null}}`), content.NewLocales("en", "nl"), []string{"en"})
	if err != nil {
		t.Fatal(err)
	}

	if update.Adding() || len(update.Shared) != 0 || !reflect.DeepEqual(update.Localized, map[string]any{"motto": nil}) {
		t.Errorf("%+v", update)
	}
}

func TestAnUpdateAddingATranslationNeedsATitleAndNamesEveryFaultTogether(t *testing.T) {
	moods := content.MustDeclare[Moods](content.Options{Plural: "moods"})

	_, err := moods.ParseUpdate([]byte(`{"data":{"rank":"x"}}`), content.NewLocales("en", "nl"), []string{"nl"})

	faults, ok := err.(content.FieldErrors)
	if !ok || len(faults) != 2 || faults["title"] == nil || faults["rank"] == nil {
		t.Errorf("%#v", err)
	}
}

type Contact struct {
	Heading string  `json:"heading" cms:"localized"`
	Motto   *string `json:"motto" cms:"localized" default:"hello"`
	Email   string  `json:"email"`
	Rows    int64   `json:"rows" default:"3"`
	Phone   *string `json:"phone"`
}

func TestAGlobalsFirstWriteFillsEveryFieldItLeavesOutAsACreateDoesAndNamesEveryFaultTogether(t *testing.T) {
	contact := content.MustDeclareGlobal[Contact](content.Options{})
	locales := content.NewLocales("en", "nl")

	update, err := contact.ParseGlobalWrite([]byte(`{"data":{"heading":"Hoi","email":" a@b.nl "},"locale":"nl"}`), locales, nil)
	if err != nil {
		t.Fatal(err)
	}
	if !update.Creating() || !update.Adding() {
		t.Errorf("%+v", update)
	}
	if want := map[string]any{"email": "a@b.nl"}; !reflect.DeepEqual(update.Shared, want) {
		t.Errorf("shared %v, want only what was given %v", update.Shared, want)
	}
	if want := map[string]any{"email": "a@b.nl", "rows": int64(3), "phone": nil}; !reflect.DeepEqual(update.Record, want) {
		t.Errorf("record %v, want %v", update.Record, want)
	}
	if want := map[string]any{"heading": "Hoi", "motto": "hello"}; !reflect.DeepEqual(update.Translation, want) {
		t.Errorf("translation %v, want %v", update.Translation, want)
	}

	_, err = contact.ParseGlobalWrite([]byte(`{"data":{"rows":"x"},"locale":"nl"}`), locales, nil)
	faults, ok := err.(content.FieldErrors)
	if !ok || len(faults) != 3 || faults["heading"] == nil || faults["email"] == nil || faults["rows"] == nil {
		t.Errorf("%#v", err)
	}
}

func TestAWriteOfAGlobalThatIsThereKeepsWhatItLeavesOutAndHasNoTitle(t *testing.T) {
	contact := content.MustDeclareGlobal[Contact](content.Options{})
	locales := content.NewLocales("en", "nl")

	update, err := contact.ParseGlobalWrite([]byte(`{"data":{"rows":4}}`), locales, []string{"en"})
	if err != nil {
		t.Fatal(err)
	}
	if update.Creating() || update.Adding() || !reflect.DeepEqual(update.Shared, map[string]any{"rows": int64(4)}) || len(update.Localized) != 0 {
		t.Errorf("%+v", update)
	}

	added, err := contact.ParseGlobalWrite([]byte(`{"data":{"heading":"Hoi"},"locale":"nl"}`), locales, []string{"en"})
	if err != nil || added.Creating() || !added.Adding() || len(added.Shared) != 0 {
		t.Errorf("%+v, %v", added, err)
	}

	if _, err := contact.ParseGlobalWrite([]byte(`{"data":{"title":"x"}}`), locales, []string{"en"}); err == nil {
		t.Error("a global has no title")
	}
}
