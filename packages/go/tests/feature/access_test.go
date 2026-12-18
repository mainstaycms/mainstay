package feature_test

import (
	"maps"
	"net/http"
	"net/http/httptest"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"mainstay/access"
	"mainstay/tests"
)

const adminSecret = "mst_FakeAdmin"

func TestNobodyLearnsOnlyThatAPrivateTypeExists(t *testing.T) {
	client := seededClient(t)

	for _, path := range []string{
		"/types/memo", "/entries/memo", "/entries/memo/1", "/entries/memo/999", "/entries/memo/99999999999999999999",
		"/entries/memo?sort=code", "/entries/memo?sort=title;drop", "/entries/memo?sort=%zz",
		"/entries/memo/1?token=" + adminSecret,
	} {
		client.GetJSON(apiRoot+path).AssertStatus(401).
			AssertHeader("WWW-Authenticate", "Bearer").
			AssertExactJSON(map[string]string{"message": "Unauthenticated."})
	}
	client.GetJSON(apiRoot+"/types").AssertOK().AssertJSONCount("data", 9)
}

func TestABearerSecretThatIsNotStoredIsRefusedEverywhere(t *testing.T) {
	client := seededClient(t)

	for _, header := range []string{
		"Bearer mst_nope", "Bearer " + strings.ToUpper(adminSecret), "Bearer " + adminSecret[:len(adminSecret)-1],
		"Bearer " + adminSecret + "0", "Bearer  " + adminSecret, "Bearer " + access.HashSecret(adminSecret), "Bearer", "Bearer mst_%",
	} {
		for _, path := range []string{"", "/types", "/entries/note", "/entries/nope", "/entries/note?perPage=0", "/entries/note?sort=a;b"} {
			client.WithHeader("Authorization", header).GetJSON(apiRoot + path).AssertStatus(401)
		}
	}
	client.WithHeader("Authorization", "bEARER "+adminSecret).GetJSON(apiRoot + "/entries/memo/1").AssertOK()
	client.WithHeader("Authorization", "Basic "+adminSecret).GetJSON(apiRoot + "/entries/memo/1").AssertStatus(401)
}

func TestAnInternalFieldIsThereOnlyForWhoMayEditTheType(t *testing.T) {
	client := seededClient(t)
	editor := client.WithHeader("Authorization", "Bearer "+adminSecret)

	editor.GetJSON(apiRoot+"/entries/memo/1").AssertOK().AssertJSONPath("code", "walnut")
	editor.GetJSON(apiRoot + "/entries/blog_post?sort=-budget").AssertOK()

	reader := client.WithHeader("Authorization", "Bearer mst_FakeViewer")
	for path, hidden := range map[string]string{
		"/entries/memo/1": "code", "/entries/memo": "code", "/types/memo": "code",
		"/entries/blog_post/101": "budget", "/types": "budget",
	} {
		body := reader.GetJSON(apiRoot + path).AssertOK().Body
		if strings.Contains(string(body), `"`+hidden+`"`) {
			t.Errorf("%s: %s is in %s", path, hidden, body)
		}
	}
	reader.GetJSON(apiRoot + "/entries/blog_post?sort=budget").AssertStatus(422).
		AssertExactJSON(map[string]string{"message": `cannot sort by "budget"`})
}

func TestTheTokenCommandStoresOnlyAHashAndARefusalStoresNothing(t *testing.T) {
	client := seededClient(t)
	tokens := func() int {
		t.Helper()
		count, err := db.Table("mainstay_tokens").Count(client.Context())
		if err != nil {
			t.Fatal(err)
		}

		return count
	}
	secretPattern := regexp.MustCompile(`mst_[A-Za-z0-9]{48}`)
	seeded := tokens()

	for _, args := range [][]string{
		{"nobody@example.test", "x"},
		{"ádmin@example.test", "x"},
		{"admin@example.test"},
		{"admin@example.test", "   "},
		{"admin@example.test", strings.Repeat("x", 256)},
		{"admin@example.test", "x", "--capability="},
		{"admin@example.test", "x", "--capability=Edit_memos"},
		{"viewer@example.test", "x", "--capability=*"},
		{"restricted@example.test", "x", "--capability=edit_memos", "--capability=edit_entries"},
	} {
		result := client.CommandArgs(append([]string{"mainstay:token"}, args...)).AssertFailed()
		if secretPattern.MatchString(result.Stdout + result.Stderr) {
			t.Errorf("%q printed a secret", args)
		}
	}
	if got := tokens(); got != seeded {
		t.Fatalf("refusals stored %d tokens", got-seeded)
	}

	result := client.CommandArgs([]string{"mainstay:token", "ADMIN@Example.Test", " ci ", "--capability=edit_memos", "--quiet"}).AssertSuccessful()
	secret := strings.TrimSpace(result.Stdout)
	if !secretPattern.MatchString(secret) {
		t.Fatalf("got %q", result.Stdout)
	}
	stored, err := db.Table("mainstay_tokens").Where("name", "=", "ci").Where("token_hash", "=", access.HashSecret(secret)).Count(client.Context())
	if err != nil || stored != 1 {
		t.Fatalf("got %d, %v", stored, err)
	}
	client.WithHeader("Authorization", "Bearer "+secret).GetJSON(apiRoot+"/entries/memo/1").AssertOK().AssertJSONPath("code", "walnut")

	if _, err := db.Table("mainstay_users").Where("email", "=", "admin@example.test").Delete(client.Context()); err != nil {
		t.Fatal(err)
	}
	client.WithHeader("Authorization", "Bearer "+secret).GetJSON(apiRoot).AssertStatus(401)
}

// whole is an answer but for the moment it was given at.
func whole(response *webtest.Response) string {
	header := response.Header.Clone()
	header.Del("Date")

	return strconv.Itoa(response.Status) + "\n" + fmtHeader(header) + "\n" + response.Body
}

func fmtHeader(header http.Header) string {
	var out strings.Builder
	for _, name := range slices.Sorted(maps.Keys(header)) {
		out.WriteString(name + ": " + strings.Join(header[name], ",") + "\n")
	}

	return out.String()
}

// privateHandles are the handles of the types nobody may not read, whatever their shape.
func privateHandles() []string {
	var handles []string
	for _, declared := range tests.Types {
		if !declared.Public {
			handles = append(handles, declared.Handle)
		}
	}

	return handles
}

// Each route naming a type, with what a request could hold that is judged
// without the type, and what the type would be judged by: all of it is for
// the 401, so the same for every handle.
var namingAType = []struct{ method, path, body string }{
	{"GET", "/types/{type}", ""},
	{"GET", "/entries/{type}", ""},
	{"GET", "/entries/{type}?locale=de&depth=9&sort=nope&perPage=0", ""},
	{"GET", "/entries/{type}?sort=nope&where=%7B%22nope%22%3A%7B%22%3C%22%3A1%7D%7D", ""},
	{"GET", "/entries/{type}?page=abc&perPage=1000&where=%7B", ""},
	{"GET", "/entries/{type}/1", ""},
	{"GET", "/entries/{type}/999999?locale=de&depth=9", ""},
	{"POST", "/entries/{type}", `{"data":{"title":"x"}}`},
	{"POST", "/entries/{type}", `{"data":{"title":"x"},"locale":"de"}`},
	{"POST", "/entries/{type}", `{not json`},
	{"PATCH", "/entries/{type}/1", `{"data":{"title":"x"}}`},
	{"PATCH", "/entries/{type}/999999", `{not json`},
	{"DELETE", "/entries/{type}/1", ""},
	{"GET", "/globals/{type}", ""},
	{"GET", "/globals/{type}?locale=de&depth=9", ""},
	{"PUT", "/globals/{type}", `{"data":{"title":"x"},"locale":"en"}`},
	{"PUT", "/globals/{type}", `{not json`},
	{"GET", "/drafts?type={type}", ""},
	{"GET", "/drafts?type={type}&entry=1&locale=de", ""},
	{"POST", "/drafts", `{"type":"{type}","data":{"title":"x"}}`},
	{"POST", "/drafts", `{"type":"{type}","entry":1,"draft":1,"data":{"title":"x"}}`},
}

func sendRaw(client *laraveltest.Client, method, path, body string) *webtest.Response {
	request := httptest.NewRequest(method, apiRoot+path, strings.NewReader(body))
	if body != "" {
		request.Header.Set("Content-Type", "application/json")
	}
	request.Header.Set("Accept", "application/json")

	return client.Do(request)
}

func TestNobodyIsAnsweredAlikeNamingATypeItMayNotRead(t *testing.T) {
	client := seededClient(t)
	handles := append(privateHandles(), "a%00b", "%20")

	for _, route := range namingAType {
		named := func(handle string) *webtest.Response {
			return sendRaw(client, route.method, strings.ReplaceAll(route.path, "{type}", handle), strings.ReplaceAll(route.body, "{type}", handle))
		}
		missing := named("nope")
		missing.AssertStatus(401).AssertHeader("WWW-Authenticate", "Bearer").AssertExactJSON(map[string]string{"message": "Unauthenticated."})
		for _, handle := range handles {
			if got, want := whole(named(handle)), whole(missing); got != want {
				t.Errorf("%s %s as %q answered\n%s\nwant\n%s", route.method, route.path, handle, got, want)
			}
		}
	}
}

func TestADraftsSaveNamingNoTypeIsAnsweredAsOneNamingAPrivateType(t *testing.T) {
	client := seededClient(t)
	want := whole(sendRaw(client, "POST", "/drafts", `{"type":"memo","data":{}}`))

	for _, body := range []string{`{"data":{"title":"x"}}`, `{not json`, `{"type":"","data":{}}`, `{"type":"a\u0000b","data":{}}`, `{"type":null}`, ``} {
		if got := whole(sendRaw(client, "POST", "/drafts", body)); got != want {
			t.Errorf("%s answered\n%s\nwant\n%s", body, got, want)
		}
	}
	sendRaw(client, "POST", "/drafts", `{"type":"memo","data":{}}`).AssertStatus(401)
	for _, body := range []string{`{"type":"memo","data":"\ud800"}`, `{"type":"memo","type":"memo"}`, `{"type":"nope","data":"\ud800"}`} {
		first, second := sendRaw(client, "POST", "/drafts", body), sendRaw(client, "POST", "/drafts", strings.ReplaceAll(body, "memo", "nope"))
		if first.Status != second.Status || first.Body != second.Body {
			t.Errorf("%s answered %d, with another handle %d", body, first.Status, second.Status)
		}
	}
}

func TestNobodyNamingAPublicTypeOfAnotherShapeIsAnswered404AndATokenIsAnsweredAsBefore(t *testing.T) {
	client := seededClient(t)
	sendRaw(client, "GET", "/globals/note", "").AssertStatus(404)
	sendRaw(client, "GET", "/entries/footer", "").AssertStatus(404)
	sendRaw(client, "PUT", "/globals/note", `{"data":{}}`).AssertStatus(404)

	admin := client.WithHeader("Authorization", "Bearer "+adminSecret)
	viewer := client.WithHeader("Authorization", "Bearer mst_FakeViewer")
	for _, route := range namingAType {
		for _, handle := range []string{"nope", "a%00b"} {
			path, body := strings.ReplaceAll(route.path, "{type}", handle), strings.ReplaceAll(route.body, "{type}", handle)
			sendRaw(admin, route.method, path, body).AssertStatus(404)
		}
	}
	sendRaw(admin, "GET", "/globals/note", "").AssertStatus(404)
	sendRaw(admin, "GET", "/entries/footer", "").AssertStatus(404)
	sendRaw(viewer, "POST", "/entries/sample", `{"data":{"title":"x"}}`).AssertStatus(403)
	sendRaw(viewer, "GET", "/types/memo", "").AssertOK()
}
