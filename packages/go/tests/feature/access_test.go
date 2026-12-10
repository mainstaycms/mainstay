package feature_test

import (
	"regexp"
	"strings"
	"testing"

	"go.laravel.com/db"

	"mainstay/access"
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
	client.GetJSON(apiRoot+"/types").AssertOK().AssertJSONCount("data", 8)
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
