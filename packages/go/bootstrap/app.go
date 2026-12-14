package bootstrap

import (
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/mysql"
	"go.laravel.com/db/postgres"
	"go.laravel.com/db/sqlite"
	framework "go.laravel.com/middleware"

	"mainstay/actions"
	"mainstay/commands"
	"mainstay/middleware"
	"mainstay/routes"
	"mainstay/services"
)

func Options() laravel.Options {
	return laravel.Options{
		Routes: laravel.Routes{
			API:       routes.API,
			APIPrefix: services.APIPrefix,
			Health:    services.HealthPath,
			Bare:      routes.Media,
		},

		// Media files, originals included, which no URL of this disk reaches: it
		// has no mount.
		Configure: func(cfg *config.Config, _ *config.Env) {
			cfg.Filesystems.Disks[actions.MediaDisk] = config.LocalDisk{Root: "storage/app/media"}
		},

		Middleware: func(m *laravel.Middleware, cfg *config.Config) {
			m.Global.Append(middleware.RequireSigningKey(cfg.App))
			m.Global.Append(middleware.RejectMalformedPath{APIPrefix: services.APIPrefix})
			// There are no HTML forms here, and a form sent to create is to be
			// refused as one, not routed as the method it spoofs.
			m.Remove(framework.SpoofMethods{})
		},

		// The scheme of DATABASE_URL picks one. Content tables come from
		// mainstay:sync, so there are no migrations.
		Drivers: []db.Driver{postgres.Driver, mysql.Driver, sqlite.Driver},

		Commands: commands.All,

		Services: laravel.BuildServices(services.New),
	}
}
