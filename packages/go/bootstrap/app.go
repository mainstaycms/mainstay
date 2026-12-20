package bootstrap

import (
	laravel "go.laravel.com"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/mysql"
	"go.laravel.com/db/postgres"
	"go.laravel.com/db/sqlite"
	framework "go.laravel.com/middleware"

	"mainstay/actions"
	"mainstay/commands"
	"mainstay/identity"
	"mainstay/middleware"
	"mainstay/routes"
	"mainstay/services"
)

func Options() laravel.Options {
	return laravel.Options{
		Routes: laravel.Routes{
			Web:       routes.Admin,
			API:       routes.API,
			APIPrefix: services.APIPrefix,
			Health:    services.HealthPath,
			Bare:      routes.Media,
		},

		// Media files, originals included, which no URL of this disk reaches: it
		// has no mount.
		Configure: configure,

		Register: func(app *laravel.Registrar) error {
			env := app.Env()
			app.Mailer("smtp", identity.SMTP{
				Host:     env.String("MAIL_HOST", "127.0.0.1"),
				Port:     env.String("MAIL_PORT", "25"),
				Username: env.String("MAIL_USERNAME", ""),
				Password: env.String("MAIL_PASSWORD", ""),
			})

			return nil
		},

		Users: []laravel.UserProvider{laravel.Users[actions.Account](actions.Accounts{})},

		Middleware: func(m *laravel.Middleware, cfg *config.Config) {
			m.Global.Append(middleware.RequireSigningKey(cfg.App))
			m.Global.Append(middleware.RejectMalformedPath{APIPrefix: services.APIPrefix})
			// There are no HTML forms here, and a form sent to create is to be
			// refused as one, not routed as the method it spoofs.
			m.Remove(framework.SpoofMethods{})

			// A mailed token is compared exactly as sent, so one with a space or
			// an invisible character at an end is a different token, not a typo
			// to forgive.
			m.Replace(framework.TrimStrings{Except: []string{identity.TokenField}})

			// The admin's own form token sets no cookie, and the account is the
			// session's.
			m.Remove(framework.ValidateCSRFToken{})
			m.Web.Append(middleware.VerifyFormToken{})
			m.Web.Append(auth.Session[actions.Account]{})
		},

		// The scheme of DATABASE_URL picks one. Content tables come from
		// mainstay:sync, so there are no migrations.
		Drivers: []db.Driver{postgres.Driver, mysql.Driver, sqlite.Driver},

		Commands: commands.All,

		Services: laravel.BuildServices(services.New),
	}
}

// configure fixes what the contract fixes of the admin's session: its own
// cookie, kept on the server so that signing out ends it, and mail over SMTP
// unless MAIL_MAILER says otherwise.
func configure(cfg *config.Config, env *config.Env) {
	cfg.Filesystems.Disks[actions.MediaDisk] = config.LocalDisk{Root: "storage/app/media"}

	cfg.Session.Driver = "database"
	cfg.Session.Table = actions.SessionsTable
	cfg.Session.Cookie = "mainstay_session"
	if env.String("MAIL_MAILER", "") == "" {
		cfg.Mail.Mailer = "smtp"
	}
}
