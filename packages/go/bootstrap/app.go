package bootstrap

import (
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/mysql"
	"go.laravel.com/db/postgres"
	"go.laravel.com/db/sqlite"

	"mainstay/commands"
	"mainstay/middleware"
	"mainstay/routes"
	"mainstay/services"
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

		// The scheme of DATABASE_URL picks one. Content tables come from
		// mainstay:sync, so there are no migrations.
		Drivers: []db.Driver{postgres.Driver, mysql.Driver, sqlite.Driver},

		Commands: commands.All,

		Services: laravel.BuildServices(services.New),
	}
}
