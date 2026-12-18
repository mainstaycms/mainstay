package feature_test

import (
	"encoding/json"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"mainstay/actions"
	"mainstay/tests"
)

const footer = apiRoot + "/globals/footer"

func asToken(t *testing.T, secret string) *laraveltest.Client {
	t.Helper()

	return seededClient(t).WithHeader("Authorization", "Bearer "+secret)
}

func putFooter(client *laraveltest.Client, body string) *webtest.Response {
	return client.PutBody(footer, "application/json", []byte(body))
}

func idOf(t *testing.T, response *webtest.Response) int {
	t.Helper()
	var payload struct{ ID int }
	if err := json.Unmarshal([]byte(response.Body), &payload); err != nil {
		t.Fatal(err)
	}

	return payload.ID
}

// footerRows counts what both tables of the footer hold.
func footerRows(t *testing.T, client *laraveltest.Client) [2]int {
	t.Helper()
	var counted [2]int
	for index, table := range []string{"footer", "footer_locales"} {
		count, err := db.Table(table).Count(client.Context())
		if err != nil {
			t.Fatal(err)
		}
		counted[index] = count
	}

	return counted
}

func TestAGlobalIsThereOnlyInTheLocalesItWasWrittenIn(t *testing.T) {
	nobody := seededClient(t)
	client := nobody.WithHeader("Authorization", "Bearer mst_FakeAdmin")
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 7, 890_000_000, time.UTC))

	for _, locale := range []string{"", "?locale=nl"} {
		client.GetJSON(footer + locale).AssertStatus(404)
		nobody.GetJSON(footer + locale).AssertStatus(404)
	}

	first := putFooter(client, `{"data":{"line":" Hallo ","email":"a@b.nl"},"locale":"nl"}`).AssertOK()
	// A sequence is not rolled back with a test's transaction, so the id is whatever it gave.
	first.AssertExactJSON(map[string]any{
		"id": idOf(t, first), "type": "footer", "locale": "nl", "createdAt": "2027-03-04T05:06:07Z", "updatedAt": "2027-03-04T05:06:07Z",
		"line": "Hallo", "note": nil, "email": "a@b.nl", "rows": 3, "hidden": nil,
	})
	client.GetJSON(footer+"?locale=nl").AssertOK().AssertJSONPath("line", "Hallo")
	client.GetJSON(footer).AssertStatus(404)
	client.GetJSON(footer + "?locale=de").AssertStatus(422)
}

func TestAnotherLocaleIsAddedWithTheSharedFieldsKept(t *testing.T) {
	client := asToken(t, "mst_FakeAdmin")
	id := idOf(t, putFooter(client, `{"data":{"line":"Hallo","email":"a@b.nl","rows":9},"locale":"nl"}`).AssertOK())

	putFooter(client, `{"data":{"note":"x"},"locale":"en"}`).AssertStatus(422).AssertJSONPath("errors.line.0", "line is required")
	putFooter(client, `{"data":{"line":"Hello"},"locale":"en"}`).AssertOK().
		AssertJSONPath("id", id).AssertJSONPath("email", "a@b.nl").AssertJSONPath("rows", 9).AssertJSONPath("note", nil)
	client.GetJSON(footer+"?locale=nl").AssertOK().AssertJSONPath("line", "Hallo")

	if got := footerRows(t, client); got != [2]int{1, 2} {
		t.Errorf("rows %v, want one record in two locales", got)
	}
}

func TestAWriteChangesOnlyTheFieldsItGives(t *testing.T) {
	client := asToken(t, "mst_FakeAdmin")
	putFooter(client, `{"data":{"line":"Hello","note":"n","email":"a@b.nl","rows":9},"locale":"en"}`).AssertOK()
	putFooter(client, `{"data":{"line":"Hallo","note":"m","email":"a@b.nl"},"locale":"nl"}`).AssertOK()

	putFooter(client, `{"data":{"email":"c@d.nl","note":null}}`).AssertOK().
		AssertJSONPath("email", "c@d.nl").AssertJSONPath("note", nil).AssertJSONPath("rows", 9).AssertJSONPath("line", "Hello")
	client.GetJSON(footer+"?locale=nl").AssertOK().
		AssertJSONPath("email", "c@d.nl").AssertJSONPath("note", "m").AssertJSONPath("line", "Hallo")
	putFooter(client, `{"data":{}}`).AssertOK().AssertJSONPath("email", "c@d.nl")
}

func TestARefusedWriteLeavesAGlobalNeverWrittenUnwritten(t *testing.T) {
	client := asToken(t, "mst_FakeAdmin")

	for body, status := range map[string]int{
		`{"data":{"line":"Hello"},"locale":"nl"}`:                                422,
		`{"data":{"line":"Hello","email":"a@b.nl","title":"x"},"locale":"nl"}`:   422,
		`{"data":{"line":"Hello","email":"a@b.nl","rows":"many"},"locale":"nl"}`: 422,
		`{"data":{"line":"Hello","email":"a@b.nl"}}`:                             404,
		`{"data":{"line":"Hello","email":"a@b.nl"},"locale":" "}`:                404,
		`{not json`: 404,
		`{"data":{"line":"Hello","email":"a@b.nl"},"locale":5}`: 422,
		`{"data":[],"locale":"nl"}`:                             422,
	} {
		putFooter(client, body).AssertStatus(status)
		if got := footerRows(t, client); got != [2]int{} {
			t.Fatalf("%s left rows %v", body, got)
		}
	}
}

func TestWhoMayWriteIsDecidedFromTheGlobalsOwnCapabilities(t *testing.T) {
	client := seededClient(t)
	body := `{"data":{"line":"Hello","email":"a@b.nl"},"locale":"en"}`

	for secret, status := range map[string]int{
		"":                    401,
		"mst_FakeViewer":      403,
		"mst_FakeDrafter":     403,
		"mst_FakeFooterEdit":  403,
		"mst_FakeLocked":      403,
		"mst_FakeFooter":      200,
		"mst_FakeAdmin":       200,
		"mst_FakeAuthor":      403,
		"Bearer-not-a-secret": 401,
	} {
		caller := client
		if secret != "" {
			caller = client.WithHeader("Authorization", "Bearer "+secret)
		}
		// A refused caller is refused whatever the body holds.
		for _, sent := range []string{body, `{not json`, `{"data":{"bogus":1}}`} {
			response := caller.PutBody(footer, "application/json", []byte(sent))
			if status == 200 {
				if sent == body {
					response.AssertOK()
				}

				continue
			}
			response.AssertStatus(status)
			if status == 401 {
				response.AssertHeader("WWW-Authenticate", "Bearer")
			}
		}
	}
}

func TestEntryCapabilitiesDoNotWriteAGlobal(t *testing.T) {
	client := asToken(t, "mst_FakeDrafter")
	client.PutBody(footer, "application/json", []byte(`{}`)).AssertStatus(403)
	client.PutBody(apiRoot+"/globals/vault", "application/json", []byte(`{}`)).AssertStatus(403)
}

func TestTheChecksOfAGlobalWriteComeInTheContractsOrder(t *testing.T) {
	nobody := seededClient(t)
	admin := nobody.WithHeader("Authorization", "Bearer mst_FakeAdmin")
	tooLarge := []byte(strings.Repeat(" ", 1<<20+1))

	// A body that is too large is a 413 before it is a missing locale, and a
	// body that cannot be read names none.
	admin.PutBody(footer, "application/json", tooLarge).AssertStatus(413)
	admin.PutBody(footer, "text/plain", tooLarge).AssertStatus(413)
	admin.PutBody(footer, "text/plain", []byte(`{"data":{},"locale":"nl"}`)).AssertStatus(404)
	admin.PutBody(footer, "application/json", []byte(`{"data":{},"locale":5}`)).AssertStatus(422)

	putFooter(admin, `{"data":{"line":"Hello","email":"a@b.nl"},"locale":"en"}`).AssertOK()
	admin.PutBody(footer, "text/plain", []byte(`{"data":{},"locale":"nl"}`)).AssertStatus(422)
	admin.PutBody(footer, "application/json", []byte(`{"data":{"bogus":1,"rows":"x"}}`)).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
	// Nobody is told no more of a handle it may not read than of one no type has.
	for handle, nobodys := range map[string]int{"nope": 401, "article": 404, "memo": 401} {
		for caller, status := range map[*laraveltest.Client]int{admin: 404, nobody: nobodys} {
			caller.PutBody(apiRoot+"/globals/"+handle, "application/json", []byte(`{not json`)).AssertStatus(status)
			caller.GetJSON(apiRoot + "/globals/" + handle).AssertStatus(status)
		}
	}
}

func TestAPrivateGlobalIsRefusedToNobodyWrittenOrNot(t *testing.T) {
	client := seededClient(t)
	vault := apiRoot + "/globals/vault"

	client.GetJSON(vault).AssertStatus(401).AssertHeader("WWW-Authenticate", "Bearer")
	client.WithHeader("Authorization", "Bearer mst_FakeViewer").GetJSON(vault).AssertStatus(404)
	client.WithHeader("Authorization", "Bearer mst_FakeAdmin").PutBody(vault, "application/json", []byte(`{"data":{"text":"t"},"locale":"en"}`)).AssertOK()
	client.GetJSON(vault).AssertStatus(401)
	client.WithHeader("Authorization", "Bearer mst_FakeViewer").GetJSON(vault).AssertOK().AssertJSONPath("text", "t")
}

func TestAnInternalFieldIsSeenOnlyThroughTheGlobalsOwnEditCapability(t *testing.T) {
	client := seededClient(t)
	putFooter(client.WithHeader("Authorization", "Bearer mst_FakeAdmin"),
		`{"data":{"line":"Hello","email":"a@b.nl","hidden":"shh"},"locale":"en"}`).AssertOK().AssertJSONPath("hidden", "shh")

	for secret, sees := range map[string]bool{
		"mst_FakeAdmin": true, "mst_FakeFooter": true, "mst_FakeFooterEdit": true, "mst_FakeViewer": false, "mst_FakeDrafter": false, "": false,
	} {
		caller := client
		if secret != "" {
			caller = client.WithHeader("Authorization", "Bearer "+secret)
		}
		body := caller.GetJSON(footer).AssertOK().Body
		if strings.Contains(string(body), `"hidden"`) != sees {
			t.Errorf("%q: internal field seen is not %t in %s", secret, sees, body)
		}
		description := caller.GetJSON(apiRoot + "/types/footer").AssertOK().Body
		if strings.Contains(string(description), `"hidden"`) != sees {
			t.Errorf("%q: internal field described is not %t in %s", secret, sees, description)
		}
	}
}

func TestAGlobalIsDescribedWithoutATitleAndIsNoEntryType(t *testing.T) {
	nobody := seededClient(t)
	client := nobody.WithHeader("Authorization", "Bearer mst_FakeAdmin")

	description := client.GetJSON(apiRoot+"/types/footer").AssertOK().
		AssertJSONPath("shape", "global").AssertJSONPath("routed", false).AssertJSONPath("input.title", "Footer")
	if strings.Contains(string(description.Body), `"title":{`) {
		t.Errorf("a global has no title: %s", description.Body)
	}
	client.GetJSON(apiRoot+"/types").AssertOK().AssertJSONPath("data.5.handle", "footer").AssertJSONPath("data.6.handle", "vault")
	nobody.GetJSON(apiRoot+"/types").AssertOK().AssertJSONCount("data", 9)

	for _, caller := range []*laraveltest.Client{client, nobody} {
		for _, path := range []string{"/entries/footer", "/entries/footer/1", "/globals"} {
			caller.GetJSON(apiRoot + path).AssertStatus(404)
		}
	}
	client.GetJSON(apiRoot + "/entries/vault").AssertStatus(404)
	client.GetJSON(apiRoot + "/globals/sample").AssertStatus(404)
	client.PostBody(apiRoot+"/entries/vault", "application/json", []byte(`{"data":{}}`)).AssertStatus(404)
	nobody.GetJSON(apiRoot + "/entries/vault").AssertStatus(401)
	nobody.GetJSON(apiRoot + "/globals/sample").AssertStatus(401)
	nobody.PostBody(apiRoot+"/entries/vault", "application/json", []byte(`{"data":{}}`)).AssertStatus(401)
	for _, method := range []string{"POST", "PATCH", "DELETE"} {
		request := httptest.NewRequest(method, footer, strings.NewReader(`{"data":{"line":"x"},"locale":"en"}`))
		request.Header.Set("Content-Type", "application/json")
		client.Do(request).AssertStatus(405)
	}
	if got := footerRows(t, client); got != [2]int{} {
		t.Errorf("rows %v", got)
	}
}

func TestTheGlobalsStampIsTheTimeOfTheWriteInEveryLocale(t *testing.T) {
	client := asToken(t, "mst_FakeAdmin")
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 7, 0, time.UTC))
	putFooter(client, `{"data":{"line":"Hello","email":"a@b.nl"},"locale":"en"}`).AssertOK()
	putFooter(client, `{"data":{"line":"Hallo"},"locale":"nl"}`).AssertOK().AssertJSONPath("createdAt", "2027-03-04T05:06:07Z")

	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 9, 0, time.UTC))
	putFooter(client, `{"data":{}}`).AssertOK().AssertJSONPath("updatedAt", "2027-03-04T05:06:09Z").AssertJSONPath("createdAt", "2027-03-04T05:06:07Z")
	client.GetJSON(footer+"?locale=nl").AssertOK().AssertJSONPath("updatedAt", "2027-03-04T05:06:09Z")

	// The clock going back never takes the stamp with it.
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 8, 0, time.UTC))
	putFooter(client, `{"data":{"email":"x@y.nl"}}`).AssertOK().AssertJSONPath("updatedAt", "2027-03-04T05:06:09Z")
}

func TestTheTokenCommandHandsOutAGlobalsCapabilitiesByItsHandle(t *testing.T) {
	client := seededClient(t)
	mint := func(email string, capabilities ...string) *laraveltest.CommandResult {
		args := append([]string{"mainstay:token", email, "x"}, capabilities...)

		return client.CommandArgs(args)
	}

	mint("footer@example.test", "--capability=edit_footer", "--capability=publish_footer").AssertSuccessful()
	mint("admin@example.test", "--capability=edit_globals", "--capability=publish_vault").AssertSuccessful()
	mint("footer@example.test", "--capability=edit_footers").AssertFailed()
	mint("footer@example.test", "--capability=edit_globals").AssertFailed()
	mint("footer@example.test", "--capability=publish_vault").AssertFailed()
	mint("footer@example.test", "--capability=edit_published_footer").AssertFailed()
	mint("locked@example.test", "--capability=publish_footer").AssertFailed()
	mint("locked@example.test", "--capability=publish_globals").AssertFailed()
	mint("locked@example.test", "--capability=edit_globals").AssertSuccessful()
}

func TestASeedLeavesEveryGlobalUnwritten(t *testing.T) {
	client := seededClient(t)
	for _, declared := range tests.Types {
		if !declared.IsGlobal() {
			continue
		}
		written, err := actions.GlobalLocales(client.Context(), declared)
		if err != nil || len(written) != 0 {
			t.Errorf("%s is written in %v after a seed, %v", declared.Handle, written, err)
		}
	}
}
