package bootstrap

import (
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db/postgres"

	"mainstay/commands"
	"mainstay/database/migrations"
	"mainstay/database/schema"
	"mainstay/middleware"
	"mainstay/routes"
	"mainstay/services"

	"go.laravel.com/db"
)

const apiPrefix = "/api/mainstay"

func Options() laravel.Options {
	return laravel.Options{
		Routes: laravel.Routes{
			API:       routes.API,
			APIPrefix: apiPrefix,
			Health:    "/up",
		},

		Middleware: func(m *laravel.Middleware, cfg *config.Config) {
			m.Global.Append(middleware.RejectMalformedPath{APIPrefix: apiPrefix})
		},

		Drivers:    []db.Driver{postgres.Driver},
		Migrations: migrations.All,
		Schema:     schema.Dumps,

		Commands: commands.All,

		Services: laravel.BuildServices(services.New),
	}
}
