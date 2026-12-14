package feature_test

import (
	"bytes"
	"encoding/json"
	"image"
	"image/png"
	"net/http"
	"net/url"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"go.laravel.com/crypt"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/media"
	"mainstay/tests"
)

const posters = apiRoot + "/entries/poster"

// posterClient holds a public image, a restricted and a trashed document, and
// the entry 1 showing the first two.
func posterClient(t *testing.T) (*laraveltest.Client, string, string) {
	t.Helper()
	var picture bytes.Buffer
	if err := png.Encode(&picture, image.NewGray(image.Rect(0, 0, 80, 60))); err != nil {
		t.Fatal(err)
	}
	seed, err := content.ParseSeed([]byte(seedDocument), tests.Locales, tests.Types)
	if err != nil {
		t.Fatal(err)
	}
	seed.Media = []content.SeedMedia{
		{ID: 1, File: "a.png", Name: "a.png", Visibility: content.PublicItem, Focal: [2]int{50, 50}},
		{ID: 2, File: "b.txt", Name: "b.txt", Visibility: content.RestrictedItem},
		{ID: 3, File: "c.txt", Name: "c.txt", Visibility: content.PublicItem, Trashed: true},
	}
	seeded := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
	seed.Entries = map[string][]content.SeedEntry{"poster": {{
		Entry: content.Entry{
			ID: 1, CreatedAt: seeded, UpdatedAt: seeded,
			Values: map[string]any{"picture": int64(1), "sheet": int64(2)},
		},
		Translations: map[string]map[string]any{"en": {"title": "Poster"}},
	}}}

	client := tests.New(t)
	files := fstest.MapFS{"a.png": {Data: picture.Bytes()}, "b.txt": {Data: []byte("minutes")}, "c.txt": {Data: []byte("prices")}}
	if err := actions.LoadSeed(client.Context(), tests.Types, seed, files); err != nil {
		t.Fatal(err)
	}

	return client, media.Hash(picture.Bytes()), media.Hash([]byte("minutes"))
}

// signedSheet is the path and query of the restricted document, as a token reads it.
func signedSheet(t *testing.T, client *laraveltest.Client) *url.URL {
	t.Helper()
	var poster struct{ Sheet struct{ URL string } }
	body := as(client, viewerSecret).GetJSON(posters + "/1").AssertStatus(http.StatusOK).Body
	if err := json.Unmarshal([]byte(body), &poster); err != nil {
		t.Fatal(err)
	}
	address, err := url.Parse(poster.Sheet.URL)
	if err != nil {
		t.Fatal(err)
	}

	return address
}

func TestARestrictedItemIsItsIDToNobody(t *testing.T) {
	client, hash, _ := posterClient(t)
	body := client.GetJSON(posters + "/1").AssertStatus(http.StatusOK).Body
	if !strings.Contains(string(body), `"sheet":2`) || !strings.Contains(string(body), "/media/"+hash+"-40x40-50-50.webp") {
		t.Errorf("nobody read %s", body)
	}
}

func TestOnlyAWrittenCopyOfAnItemOutOfTheTrashIsServed(t *testing.T) {
	client, hash, sheet := posterClient(t)
	client.Get("/media/"+hash+"-40x40-50-50.avif").AssertStatus(http.StatusOK).AssertHeader("Content-Disposition", "inline").
		AssertHeader("Content-Security-Policy", "default-src 'none'; sandbox")
	client.WithHeader("If-None-Match", "*").Get("/media/" + hash + "-40x40-50-50.avif").AssertStatus(http.StatusNotModified)

	for _, name := range []string{
		hash + ".png", hash, hash + "-40x40-50-50.png", hash + "-41x41-50-50.webp", strings.ToUpper(hash) + "-40x40-50-50.webp",
		sheet + ".txt", media.Hash([]byte("prices")) + ".txt", "..%2foriginals%2f" + hash,
	} {
		client.Get("/media/" + name).AssertStatus(http.StatusNotFound)
	}
	// No other route of the app reaches the media disk.
	for _, path := range []string{"/storage/media/originals/" + hash, "/storage/originals/" + hash, "/originals/" + hash} {
		client.Get(path).AssertStatus(http.StatusNotFound)
	}
}

func TestASignedAddressServesItsOwnFileUntilItExpires(t *testing.T) {
	client, hash, _ := posterClient(t)
	client.TravelTo(time.Date(2027, 1, 1, 0, 0, 0, 0, time.UTC))
	address := signedSheet(t, client)

	client.Get(address.RequestURI()).AssertStatus(http.StatusOK).AssertHeader("Cache-Control", "private, no-store")
	client.WithHeader("If-None-Match", "*").Get(address.RequestURI()).AssertStatus(http.StatusOK)
	for _, refused := range []string{
		address.Path,
		address.Path + "?expires=" + address.Query().Get("expires") + "&signature=" + strings.ToUpper(address.Query().Get("signature")),
		address.Path + "?signature=" + address.Query().Get("signature"),
		strings.Replace(address.RequestURI(), "expires=", "expires=1", 1),
		"/media/s/" + hash + "-40x40-50-50.webp?" + address.RawQuery,
	} {
		client.Get(refused).AssertStatus(http.StatusForbidden)
	}

	client.TravelTo(time.Date(2027, 1, 1, 1, 0, 0, 0, time.UTC))
	client.Get(address.RequestURI()).AssertStatus(http.StatusOK)
	client.TravelTo(time.Date(2027, 1, 1, 1, 0, 1, 0, time.UTC))
	client.Get(address.RequestURI()).AssertStatus(http.StatusForbidden)
}

// A write naming a restricted item would otherwise be stored and then fail to
// sign its answer.
func TestWithoutAUsableSigningKeyEveryRequestIsRefusedAndNothingStored(t *testing.T) {
	for name, env := range map[string]map[string]string{
		"missing": {"APP_KEY": ""},
		"short":   {"APP_CIPHER": "aes-128-cbc", "APP_KEY": crypt.GenerateKey(crypt.AES128CBC)},
	} {
		t.Run(name, func(t *testing.T) {
			client := tests.New(t, laraveltest.Env(env))

			as(client, adminSecret).PostBody(posters, "application/json", []byte(`{"data":{"title":"t","picture":1}}`)).
				AssertStatus(http.StatusInternalServerError)
			client.Get(apiRoot + "/types").AssertStatus(http.StatusInternalServerError)
			client.Get("/media/s/x").AssertStatus(http.StatusInternalServerError)
			count, err := db.Table("poster").Count(client.Context())
			if err != nil || count != 0 {
				t.Errorf("%d posters stored: %v", count, err)
			}
		})
	}
}
