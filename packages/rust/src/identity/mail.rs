//! The two mails that carry a link to choose a password. Plain text, so nothing in them is markup to escape.

use laravel::mail::{self, Mailable, Message};

use super::links::{self, LIFETIME_MINUTES, Replace};
use super::user::User;

pub const RESET_SUBJECT: &str = "Reset your Mainstay password";
pub const INVITATION_SUBJECT: &str = "Your Mainstay account";

pub struct ResetLink {
    pub link: String,
}

impl Mailable for ResetLink {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(RESET_SUBJECT).text(format!(
            "Someone asked to reset the password of your Mainstay account. If that was you, choose a new one:\n\n{}\n\n\
             The link works for {LIFETIME_MINUTES} minutes. If you did not ask, ignore this mail and your password stays as it is.\n",
            self.link
        )))
    }
}

pub struct Invitation {
    pub link: String,
    pub inviter: String,
}

impl Mailable for Invitation {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(INVITATION_SUBJECT).text(format!(
            "{} invited you to Mainstay. Choose your password here:\n\n{}\n\n\
             The link works for {LIFETIME_MINUTES} minutes.\n",
            self.inviter, self.link
        )))
    }
}

/// Mails the account a link to choose a new password, unless it was mailed one in the last minute. Says nothing of
/// whether it did, to anyone.
pub async fn send_reset_link(user: &User) -> laravel::Result<()> {
    let Some(token) = links::issue(user.id, Replace::UnlessMadeInTheLastMinute).await? else {
        return Ok(());
    };

    mail::to(user.email.as_str())
        .send(ResetLink {
            link: links::address(&token, &user.email),
        })
        .await?;

    Ok(())
}

/// Mails an account with no password a link to choose its first, replacing any link it holds.
pub async fn send_invitation(user: &User, inviter: &str) -> laravel::Result<()> {
    let token = links::issue(user.id, Replace::Always)
        .await?
        .ok_or_else(|| laravel::Error::msg("an invitation always makes a link"))?;

    mail::to(user.email.as_str())
        .send(Invitation {
            link: links::address(&token, &user.email),
            inviter: inviter.to_owned(),
        })
        .await?;

    Ok(())
}
