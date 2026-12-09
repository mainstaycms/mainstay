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
	if want := map[string]any{"title": "Een", "motto": "hello"}; !reflect.DeepEqual(update.Translation, want) {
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
