package routes

import (
	"go.laravel.com/config"
	"go.laravel.com/routing"

	"mainstay/handlers/assets"
	"mainstay/handlers/media"
	"mainstay/services"
)

// Media serves the files of images and documents, and the admin's build. They
// are outside the API and its stacks: no token, cookie or session reaches
// anything more here.
func Media(route *routing.Router, _ *config.Config) {
	route.Get(services.MediaPath+"/{file}", media.Show)
	route.Get(services.SignedMediaPath+"/{file}", media.ShowSigned)
	route.Get(services.AssetsPath+"/{file}", assets.Show)
}
