package identity

import (
	"context"
	"crypto/tls"
	"fmt"
	"net"
	"net/smtp"
	"slices"
	"time"

	"go.laravel.com/mail"
)

// SMTPTimeout is how long a mail may take to hand over, so a mail server that
// stops answering does not hold a request.
const SMTPTimeout = 15 * time.Second

// SMTP is a mail transport that hands each message to one SMTP server: over
// TLS where the server offers it, and signing in where Username is set.
type SMTP struct {
	Host, Port         string
	Username, Password string
}

func (s SMTP) Send(ctx context.Context, email *mail.Email) error {
	message, err := email.MIME(ctx)
	if err != nil {
		return err
	}

	dialer := net.Dialer{Timeout: SMTPTimeout}
	connection, err := dialer.DialContext(ctx, "tcp", net.JoinHostPort(s.Host, s.Port))
	if err != nil {
		return fmt.Errorf("smtp: %w", err)
	}
	defer connection.Close()
	if err := connection.SetDeadline(time.Now().Add(SMTPTimeout)); err != nil {
		return err
	}

	client, err := smtp.NewClient(connection, s.Host)
	if err != nil {
		return fmt.Errorf("smtp: %w", err)
	}
	defer client.Close()

	if err := s.prepare(client); err != nil {
		return err
	}
	if err := deliver(client, email, message); err != nil {
		return fmt.Errorf("smtp: %w", err)
	}

	return client.Quit()
}

func (s SMTP) prepare(client *smtp.Client) error {
	if offered, _ := client.Extension("STARTTLS"); offered {
		if err := client.StartTLS(&tls.Config{ServerName: s.Host}); err != nil {
			return fmt.Errorf("smtp: %w", err)
		}
	}
	if s.Username == "" {
		return nil
	}
	if err := client.Auth(smtp.PlainAuth("", s.Username, s.Password, s.Host)); err != nil {
		return fmt.Errorf("smtp: %w", err)
	}

	return nil
}

func deliver(client *smtp.Client, email *mail.Email, message []byte) error {
	if err := client.Mail(email.From.Email); err != nil {
		return err
	}
	for _, recipient := range slices.Concat(email.To, email.CC, email.BCC) {
		if err := client.Rcpt(recipient.Email); err != nil {
			return err
		}
	}
	body, err := client.Data()
	if err != nil {
		return err
	}
	if _, err := body.Write(message); err != nil {
		return err
	}

	return body.Close()
}
