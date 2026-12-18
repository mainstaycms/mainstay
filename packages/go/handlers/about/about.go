package about

import "go.laravel.com/web"

const (
	Name    = "mainstay"
	Version = "0.1.0"
)

func Show(*web.Request) *web.Response {
	return web.JSON(map[string]string{"name": Name, "version": Version})
}
