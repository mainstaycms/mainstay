package types

import (
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/content"
)

func Index(r *web.Request) *web.Response {
	declared, err := actions.DeclaredTypes(r)
	if err != nil {
		return web.Fail(err)
	}

	descriptions := make([]content.Description, len(declared))
	for index, declaredType := range declared {
		descriptions[index] = declaredType.Describe()
	}

	return web.JSON(map[string]any{"data": descriptions})
}

func Show(r *web.Request) *web.Response {
	declared, err := actions.FindType(r, r.PathValue("type"))
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.Describe())
}
