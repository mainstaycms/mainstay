use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env, Section};

/// The server the `smtp` mailer hands mail to: plain SMTP, no STARTTLS and no AUTH.
#[derive(Clone, Debug, Section)]
pub struct Smtp {
    #[env("MAIL_HOST", default = "127.0.0.1")]
    pub host: String,

    #[env("MAIL_PORT", default = 25)]
    pub port: u16,
}

/// Mail goes out over SMTP unless `MAIL_MAILER` says otherwise: the `log` mailer would write every reset link,
/// token and all, to the log.
#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);

    mail.add_mailer("smtp", MailerConfig::custom("smtp"));

    if env.get::<String>("MAIL_MAILER").is_none() {
        mail.default = "smtp".to_owned();
    }

    mail
}
