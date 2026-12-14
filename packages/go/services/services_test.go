package services_test

import (
	"testing"

	"mainstay/services"
)

func TestEveryPathUnderMediaIsTheApps(t *testing.T) {
	addresses := services.New(nil, nil).Addresses

	for path, shadowed := range map[string]bool{"/media": true, "/media/x": true, "/media/s/x": true, "/mediax": false} {
		if got := addresses.Shadows("en", path); got != shadowed {
			t.Errorf("%s: got %v", path, got)
		}
	}
}
