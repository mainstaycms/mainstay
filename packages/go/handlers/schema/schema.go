package schema

import (
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/services"
)

// Show answers the schema of every payload the caller may be handed. The answer
// depends on the Authorization header, which no shared cache may be asked to
// tell apart.
func Show(r *web.Request) *web.Response {
	declared := services.From(r)
	document, err := declared.Schemas.Document(declared.Types, access.CallerOf(r).Views(declared.Types))
	if err != nil {
		return web.Fail(err)
	}

	response := web.JSON(nil).WithHeader("Cache-Control", "private, no-store")
	response.Body = document

	return response
}
