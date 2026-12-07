package about

import "go.laravel.com/web"

const (
	name    = "mainstay"
	version = "0.1.0"
)

func Show(*web.Request) *web.Response {
	return web.JSON(map[string]string{"name": name, "version": version})
}
