package feature_test

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/tests"
)

const apiRoot = "/api/mainstay"

const seedDocument = `{
  "locales": ["en", "nl"],
  "types": [
    {"handle": "article", "label": "Article", "plural": "articles", "public": true, "fields": [
      {"name": "views", "type": "integer", "required": true},
      {"name": "rating", "type": "number", "required": false},
      {"name": "status", "type": "select", "required": true, "options": ["draft", "live"]},
      {"name": "done", "type": "boolean", "required": false},
      {"name": "day", "type": "date", "required": false, "localized": true},
      {"name": "at", "type": "moment", "required": false},
      {"name": "body", "type": "textarea", "required": false, "localized": true}
    ]},
    {"handle": "blog_post", "label": "Blog Post", "plural": "blog_posts", "public": true, "fields": [
      {"name": "budget", "type": "integer", "required": false, "internal": true}
    ]},
    {"handle": "note", "label": "Note", "plural": "notes", "public": true, "fields": []},
    {"handle": "memo", "label": "Memo", "plural": "memos", "public": false, "fields": [
      {"name": "code", "type": "text", "required": false, "internal": true}
    ]},
    {"handle": "sample", "label": "Sample", "plural": "samples", "public": false, "fields": [
      {"name": "code", "type": "text", "required": false, "max": 8},
      {"name": "count", "type": "integer", "required": false, "min": -5},
      {"name": "score", "type": "number", "required": false},
      {"name": "weight", "type": "number", "required": true, "default": 1.5},
      {"name": "active", "type": "boolean", "required": true},
      {"name": "day", "type": "date", "required": false, "localized": true},
      {"name": "at", "type": "moment", "required": false},
      {"name": "notes", "type": "textarea", "required": false, "localized": true}
    ]},
    {"handle": "footer", "label": "Footer", "shape": "global", "public": true, "fields": [
      {"name": "line", "type": "text", "required": true, "localized": true},
      {"name": "note", "type": "text", "required": false, "localized": true},
      {"name": "email", "type": "text", "required": true},
      {"name": "rows", "type": "integer", "required": true, "default": 3},
      {"name": "hidden", "type": "text", "required": false, "internal": true}
    ]},
    {"handle": "vault", "label": "Vault", "shape": "global", "public": false, "fields": [
      {"name": "text", "type": "text", "required": false, "localized": true},
      {"name": "lead", "type": "relation", "required": false, "localized": true, "to": ["writer"]},
      {"name": "body", "type": "richText", "required": false, "localized": true}
    ]},
    {"handle": "writer", "label": "Writer", "plural": "writers", "public": true, "fields": [
      {"name": "mentor", "type": "relation", "required": false, "to": ["writer"]}
    ]},
    {"handle": "tale", "label": "Tale", "plural": "tales", "public": true, "fields": [
      {"name": "editors", "type": "relation", "required": false, "to": ["writer"], "many": true},
      {"name": "refs", "type": "relation", "required": false, "to": ["writer", "tale"], "many": true},
      {"name": "source", "type": "relation", "required": false, "to": ["writer"], "internal": true}
    ]},
    {"handle": "mood", "label": "Mood", "shape": "taxonomy", "plural": "moods", "public": true, "fields": []},
    {"handle": "song", "label": "Song", "plural": "songs", "public": true, "fields": [
      {"name": "moods", "type": "terms", "required": true, "of": "mood"}
    ]},
    {"handle": "poster", "label": "Poster", "plural": "posters", "public": true, "fields": [
      {"name": "picture", "type": "image", "required": false, "sizes": {"thumb": [40, 40]}},
      {"name": "sheet", "type": "file", "required": false, "accept": ["txt"]}
    ]},
    {"handle": "layout", "label": "Layout", "plural": "layouts", "public": false, "blocks": ["panel"], "fields": []}
  ],
  "blocks": [
    {"handle": "panel", "blocks": ["panel"], "text": true, "fields": [
      {"name": "note", "type": "text", "required": false},
      {"name": "writer", "type": "relation", "required": false, "to": ["writer"]},
      {"name": "picture", "type": "image", "required": false, "sizes": {"thumb": [40, 40]}},
      {"name": "body", "type": "richText", "required": false}
    ]}
  ],
  "entries": {
    "article": [
      {"id": 101, "createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-05T12:00:00Z",
       "fields": {"views": 5, "status": "live", "rating": 2.5, "done": true, "at": "2026-02-01T08:30:00Z"},
       "translations": {"en": {"title": "zed", "day": "2026-03-02", "body": "one\ntwo"}, "nl": {"title": "aap"}}},
      {"id": 102, "createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-06T12:00:00Z",
       "fields": {"views": 9, "status": "draft"},
       "translations": {"en": {"title": "mïke"}}},
      {"id": 103, "createdAt": "2026-01-01T09:01:00Z", "updatedAt": "2026-01-07T12:00:00Z",
       "fields": {"views": 5, "status": "live", "rating": 1, "done": false, "at": "2026-02-02T08:30:00Z"},
       "translations": {"en": {"title": "alpha", "day": "2026-03-01"}}},
      {"id": 104, "createdAt": "2026-01-01T09:02:00Z", "updatedAt": "2026-01-08T12:00:00Z",
       "fields": {"views": 1, "status": "live"},
       "translations": {"nl": {"title": "noot", "day": "2026-04-01"}}}
    ],
    "blog_post": [
      {"id": 101, "createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-01T09:00:00Z", "fields": {"budget": 7}, "translations": {"en": {"title": "Other"}}}
    ],
    "memo": [
      {"id": 1, "createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-01T09:00:00Z", "fields": {"code": "walnut"}, "translations": {"en": {"title": "Payroll"}}}
    ]
  },
  "roles": [
    {"name": "administrator", "capabilities": ["*"]},
    {"name": "viewer", "capabilities": []},
    {"name": "author", "capabilities": ["edit_samples", "edit_published_samples", "publish_samples", "delete_samples"]},
    {"name": "footer_editor", "capabilities": ["edit_footer", "publish_footer"]}
  ],
  "users": [
    {"email": "admin@example.test", "name": "Admin", "role": "administrator", "grants": [], "denials": []},
    {"email": "author@example.test", "name": "Author", "role": "author", "grants": [], "denials": []},
    {"email": "viewer@example.test", "name": "Viewer", "role": "viewer", "grants": ["*"], "denials": []},
    {"email": "restricted@example.test", "name": "Restricted", "role": "administrator", "grants": [], "denials": ["edit_blog_posts"]},
    {"email": "footer@example.test", "name": "Footer", "role": "footer_editor", "grants": [], "denials": []},
    {"email": "locked@example.test", "name": "Locked", "role": "administrator", "grants": [], "denials": ["publish_footer"]}
  ],
  "tokens": [
    {"key": "admin", "user": "admin@example.test", "capabilities": ["*"], "secret": "mst_FakeAdmin"},
    {"key": "viewer", "user": "viewer@example.test", "capabilities": ["*"], "secret": "mst_FakeViewer"},
    {"key": "drafter", "user": "admin@example.test", "capabilities": ["edit_entries"], "secret": "mst_FakeDrafter"},
    {"key": "author", "user": "author@example.test", "capabilities": ["*"], "secret": "mst_FakeAuthor"},
    {"key": "author_second", "user": "author@example.test", "capabilities": ["edit_samples", "edit_published_samples", "publish_samples", "delete_samples"], "secret": "mst_FakeAuthorSecond"},
    {"key": "footer", "user": "footer@example.test", "capabilities": ["*"], "secret": "mst_FakeFooter"},
    {"key": "footer_edit", "user": "footer@example.test", "capabilities": ["edit_footer"], "secret": "mst_FakeFooterEdit"},
    {"key": "locked", "user": "locked@example.test", "capabilities": ["*"], "secret": "mst_FakeLocked"}
  ]
}`

func seededClient(t *testing.T) *laraveltest.Client {
	t.Helper()

	return seeded(t, tests.New(t))
}

func seeded(t *testing.T, client *laraveltest.Client) *laraveltest.Client {
	t.Helper()
	seed, err := content.ParseSeed([]byte(seedDocument), tests.Locales, tests.Types)
	if err != nil {
		t.Fatal(err)
	}
	if err := actions.LoadSeed(client.Context(), tests.Types, seed, nil); err != nil {
		t.Fatal(err)
	}

	return client
}

func titlesOf(t *testing.T, body []byte) []string {
	t.Helper()
	var listing struct {
		Data []struct{ Title string }
	}
	if err := json.Unmarshal(body, &listing); err != nil {
		t.Fatal(err)
	}

	titles := make([]string, len(listing.Data))
	for index, entry := range listing.Data {
		titles[index] = entry.Title
	}

	return titles
}

func TestTheRootNamesTheApp(t *testing.T) {
	tests.New(t).GetJSON(apiRoot).AssertOK().AssertExactJSON(map[string]string{"name": "mainstay", "version": "0.1.0"})
}

func TestTypesAreListedInDeclarationOrder(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/types").AssertOK().
		AssertJSONCount("data", 9).
		AssertJSONPath("data.0.handle", "article").
		AssertJSONPath("data.1.input.title", "BlogPost").
		AssertJSONPath("data.0.input.properties.rating.type", []any{"number", "null"})
}

func TestATypeIsDescribedAndAnUnknownOneRefused(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/types/note").AssertOK().AssertJSONPath("label", "Note")
	admin := client.WithHeader("Authorization", "Bearer "+adminSecret)
	admin.GetJSON(apiRoot + "/types/nope").AssertStatus(404).AssertJSONStructure([]string{"message"})
	admin.GetJSON(apiRoot + "/types/%00").AssertStatus(404)
	admin.GetJSON(apiRoot + "/entries/a%00b").AssertStatus(404)
}

func TestAnEntryHasEveryFieldNullWhereUnset(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot + "/entries/article/102").AssertOK().AssertExactJSON(map[string]any{
		"id": 102, "type": "article", "locale": "en", "uri": nil,
		"createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-06T12:00:00Z",
		"title": "mïke", "content": nil, "views": 9, "rating": nil, "status": "draft",
		"done": nil, "day": nil, "at": nil, "body": nil,
	})
	client.GetJSON(apiRoot + "/entries/article/101").AssertOK().AssertExactJSON(map[string]any{
		"id": 101, "type": "article", "locale": "en", "uri": nil,
		"createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-05T12:00:00Z",
		"title": "zed", "content": nil, "views": 5, "rating": 2.5, "status": "live",
		"done": true, "day": "2026-03-02", "at": "2026-02-01T08:30:00Z", "body": "one\ntwo",
	})
}

func TestAnEntryOfAnotherTypeOrAMalformedIDIsNotFound(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot + "/entries/note/101").AssertStatus(404)
	client.GetJSON(apiRoot + "/entries/article/999").AssertStatus(404)
	client.GetJSON(apiRoot + "/entries/article/1.5").AssertStatus(404)
	client.GetJSON(apiRoot + "/entries/article/99999999999999999999").AssertStatus(404)
}

func TestListingPagesInIDOrderByDefault(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/entries/article?perPage=2&page=2").AssertOK().
		AssertJSONPath("meta", map[string]any{"page": 2, "perPage": 2, "total": 3, "lastPage": 2}).
		AssertJSONCount("data", 1).
		AssertJSONPath("data.0.id", 103)
}

func TestAnEmptyTypeIsOneEmptyPage(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/entries/note").AssertOK().
		AssertJSONCount("data", 0).
		AssertJSONPath("meta.lastPage", 1)
}

func TestSortOrdersTextAndPutsNullLast(t *testing.T) {
	client := seededClient(t)

	for query, want := range map[string][]string{
		"sort=title":         {"alpha", "mïke", "zed"},
		"sort=-title":        {"zed", "mïke", "alpha"},
		"sort=rating":        {"alpha", "zed", "mïke"},
		"sort=-rating":       {"zed", "alpha", "mïke"},
		"sort=views,title":   {"alpha", "zed", "mïke"},
		"sort=done":          {"alpha", "zed", "mïke"},
		"sort=-done":         {"zed", "alpha", "mïke"},
		"sort=day":           {"alpha", "zed", "mïke"},
		"sort=-at":           {"alpha", "zed", "mïke"},
		"sort=views,-title":  {"zed", "alpha", "mïke"},
		"sort=-id":           {"alpha", "mïke", "zed"},
		"sort=-createdAt":    {"alpha", "zed", "mïke"},
		"sort=%20-views%20,": {"mïke", "zed", "alpha"},
	} {
		body := client.GetJSON(fmt.Sprintf("%s/entries/article?%s", apiRoot, query)).AssertOK().Body
		got := titlesOf(t, []byte(body))
		if fmt.Sprint(got) != fmt.Sprint(want) {
			t.Errorf("%s: got %v, want %v", query, got, want)
		}
	}
}

func TestALocaleReadsOnlyWhatIsWrittenInItWithoutFallback(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/entries/article?locale=%20nl%20").AssertOK().
		AssertJSONPath("meta.total", 2).
		AssertJSONPath("data.0.title", "aap").
		AssertJSONPath("data.1.id", 104)
	client.GetJSON(apiRoot+"/entries/article?locale=nl&sort=day").AssertOK().AssertJSONPath("data.0.id", 104)
	client.GetJSON(apiRoot + "/entries/article/101?locale=nl").AssertOK().AssertExactJSON(map[string]any{
		"id": 101, "type": "article", "locale": "nl", "uri": nil,
		"createdAt": "2026-01-01T09:00:00Z", "updatedAt": "2026-01-05T12:00:00Z",
		"title": "aap", "content": nil, "views": 5, "rating": 2.5, "status": "live",
		"done": true, "day": nil, "at": "2026-02-01T08:30:00Z", "body": nil,
	})
	client.GetJSON(apiRoot + "/entries/article/102?locale=nl").AssertStatus(404)
	client.GetJSON(apiRoot + "/entries/article/104").AssertStatus(404)
}

func TestAnUnknownLocaleIsRefusedByEntriesAndIgnoredByTypes(t *testing.T) {
	client := seededClient(t)

	for _, locale := range []string{"de", "NL", "%ff", "%zz", "nl;en"} {
		for _, path := range []string{"/entries/note", "/entries/article/101"} {
			client.GetJSON(apiRoot + path + "?locale=" + locale).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
		}
	}
	client.GetJSON(apiRoot + "/types/note?locale=de").AssertOK()
}

func TestASeedNamingAnotherLocaleOrMisplacingAFieldIsRefused(t *testing.T) {
	for name, replacement := range map[string][2]string{
		"unknown locale":        {`"nl": {"title": "aap"}`, `"de": {"title": "aap"}`},
		"other locale list":     {`"locales": ["en", "nl"]`, `"locales": ["nl", "en"]`},
		"shared in translation": {`"nl": {"title": "aap"}`, `"nl": {"title": "aap", "views": 1}`},
		"localized in fields":   {`"fields": {"views": 9,`, `"fields": {"title": "x", "views": 9,`},
		"no translation":        {`{"en": {"title": "mïke"}}`, `{}`},
		"untitled translation":  {`"nl": {"title": "aap"}`, `"nl": {}`},
	} {
		broken := strings.Replace(seedDocument, replacement[0], replacement[1], 1)
		if _, err := content.ParseSeed([]byte(broken), tests.Locales, tests.Types); err == nil {
			t.Errorf("%s: want an error", name)
		}
	}
}

func TestMalformedListingParametersAreRefused(t *testing.T) {
	client := seededClient(t)

	for _, query := range []string{"page=0", "page=abc", "perPage=101", "perPage=1.5", "sort=nope", "sort=-", "sort=title,-title", "sort=uri"} {
		client.GetJSON(apiRoot + "/entries/article?" + query).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
	}
}

func TestASemicolonInTheQueryIsTakenAsGiven(t *testing.T) {
	client := seededClient(t)

	for _, query := range []string{"sort=title;drop", "perPage=10;5", "page=1;title"} {
		client.GetJSON(apiRoot + "/entries/article?" + query).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
	}
}

func TestAStrayEscapeAndARepeatedParameterAreReadAsGiven(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot + "/entries/article?x=;&y=%zz&z=%&;&depth=%201").AssertOK()
	client.GetJSON(apiRoot+"/entries/article/101?locale=de&locale=nl").AssertOK().AssertJSONPath("locale", "nl")
	client.GetJSON(apiRoot + "/entries/article/101?locale=nl&locale=de").AssertStatus(422)
	client.GetJSON(apiRoot + "/entries/article?where=%7B%7D&where=%7B%7D").AssertStatus(422)
}

func TestAPageFarPastTheLastIsEmptyAndKeepsItsNumber(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/entries/article?page=9223372036854775807&perPage=100").AssertOK().
		AssertJSONCount("data", 0).
		AssertJSONPath("meta.lastPage", 1)
}

func TestATypeHandleWithANulByteIsNotFound(t *testing.T) {
	client := seededClient(t).WithHeader("Authorization", "Bearer "+adminSecret)

	for _, handle := range []string{"%00", "article%00"} {
		client.GetJSON(apiRoot + "/entries/" + handle).AssertStatus(404)
		client.GetJSON(apiRoot + "/types/" + handle).AssertStatus(404)
	}
}

func TestAPathSegmentOfInvalidUTF8IsMalformed(t *testing.T) {
	client := seededClient(t)

	for _, path := range []string{"/entries/%FF", "/entries/a%FFb/101", "/entries/%C3", "/types/%C3%28"} {
		client.GetJSON(apiRoot + path).AssertStatus(400).AssertExactJSONStructure([]string{"message"})
	}
}

func TestAMalformedPathIsRefusedBeforeRouting(t *testing.T) {
	client := tests.New(t)

	for _, path := range []string{"/entries/article/%ff", "/%ff", "/nope/%ff"} {
		client.Get(apiRoot + path).AssertStatus(400).AssertExactJSON(map[string]string{"message": "Malformed URL."})
	}
	client.Get("/%ff").AssertStatus(400)
}

func TestASeedDeletesEveryDraft(t *testing.T) {
	client := seededClient(t)
	client.WithHeader("Authorization", "Bearer "+adminSecret).
		PostBody(apiRoot+"/drafts", "application/json", []byte(`{"type":"note","data":{"title":"left behind"}}`)).AssertOK()

	seeded(t, client)

	if count, err := db.Table("mainstay_drafts").Count(client.Context()); err != nil || count != 0 {
		t.Fatalf("%d drafts after a seed: %v", count, err)
	}
}

func TestTheSchemaIsAnsweredToNobodyAndRefusedWrongMethods(t *testing.T) {
	client := seededClient(t)

	client.GetJSON(apiRoot+"/schema?locale=nope").AssertOK().
		AssertHeader("Cache-Control", "private, no-store").
		AssertJSONPath("$schema", "https://json-schema.org/draft/2020-12/schema").
		AssertJSONPath("$defs.article.additionalProperties", false).
		AssertJSONMissing("$defs.memo")
	client.WithHeader("Authorization", "Bearer nope").GetJSON(apiRoot + "/schema").AssertStatus(401)
	client.PostBody(apiRoot+"/schema", "application/json", []byte("{}")).AssertStatus(405)
}
