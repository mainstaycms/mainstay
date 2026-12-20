package admin

import "testing"

func TestOnlyAPathOfTheAdminIsGoneBackTo(t *testing.T) {
	for address, want := range map[string]bool{
		"/admin": true, "/admin/": true, "/admin?x=1": true, "/admin/users/1": true,
		"": false, "/": false, "//evil.example": false, "/administrator": false, "/admin//evil.example": false,
		"https://evil.example/admin": false, "/admin/\\evil.example": false, "/admin\\evil": false, "/admin/x\r\nSet-Cookie: a=b": false,
	} {
		if IsAdminAddress(address) != want {
			t.Errorf("%q: %v", address, !want)
		}
	}
}
