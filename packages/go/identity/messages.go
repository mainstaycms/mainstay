package identity

import (
	"fmt"
	"net/url"
	"strings"
	"time"

	"go.laravel.com/mail"
)

// TokenField is the form field holding a mailed token, which is compared as sent.
const TokenField = "token"

// LinkLifetime is how long a reset or invitation link is good.
const LinkLifetime = 60 * time.Minute

// LinkResendInterval is how long an account waits before another reset link is mailed.
const LinkResendInterval = time.Minute

// Link is the address that chooses a password: at the configured origin and
// never at the host a request named.
func Link(origin, adminPrefix, token, email string) string {
	return strings.TrimRight(origin, "/") + adminPrefix + "/reset-password/" + url.PathEscape(token) + "?email=" + url.QueryEscape(email)
}

func ResetMessage(link string) mail.Message {
	return mail.Message{
		Subject: "Reset your Mainstay password",
		Text: fmt.Sprintf("Someone asked to reset the password of this account. Choose a new one here:\n\n%s\n\n"+
			"The link works for %d minutes. If it was not you, there is nothing to do.\n", link, int(LinkLifetime.Minutes())),
	}
}

func InvitationMessage(link, inviter string) mail.Message {
	return mail.Message{
		Subject: "Your Mainstay account",
		Text: fmt.Sprintf("%s invited you to Mainstay. Choose your password here:\n\n%s\n\n"+
			"The link works for %d minutes.\n", inviter, link, int(LinkLifetime.Minutes())),
	}
}
