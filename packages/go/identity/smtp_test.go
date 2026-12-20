package identity

import (
	"bufio"
	"context"
	"net"
	"strings"
	"testing"

	"go.laravel.com/mail"
)

// A sink that keeps what it is sent, as the contract suite's does.
func listen(t *testing.T) (port string, sent chan string) {
	t.Helper()
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { listener.Close() })
	sent = make(chan string, 1)

	go func() {
		connection, err := listener.Accept()
		if err != nil {
			return
		}
		defer connection.Close()
		reader := bufio.NewReader(connection)
		write := func(line string) { connection.Write([]byte(line + "\r\n")) }
		write("220 sink")
		var transcript strings.Builder
		inData := false
		for {
			line, err := reader.ReadString('\n')
			if err != nil {
				return
			}
			transcript.WriteString(line)
			switch {
			case inData && line == ".\r\n":
				inData = false
				write("250 kept")
			case inData:
			case strings.HasPrefix(line, "DATA"):
				inData = true
				write("354 go on")
			case strings.HasPrefix(line, "QUIT"):
				write("221 bye")
				sent <- transcript.String()

				return
			default:
				write("250 ok")
			}
		}
	}()

	_, port, _ = net.SplitHostPort(listener.Addr().String())

	return port, sent
}

func TestMailGoesToTheConfiguredServerWithTheEnvelopeOfTheEmail(t *testing.T) {
	port, sent := listen(t)
	email := &mail.Email{
		From:    mail.Addr("from@example.test"),
		To:      []mail.Address{mail.Addr("to@example.test", "Tess")},
		Subject: "Reset your Mainstay password",
		Text:    "http://127.0.0.1/admin/reset-password/abc",
	}

	if err := (SMTP{Host: "127.0.0.1", Port: port}).Send(context.Background(), email); err != nil {
		t.Fatal(err)
	}

	transcript := <-sent
	for _, want := range []string{"MAIL FROM:<from@example.test>", "RCPT TO:<to@example.test>", "Subject: Reset your Mainstay password", "http://127.0.0.1/admin/reset-password/abc"} {
		if !strings.Contains(transcript, want) {
			t.Errorf("the server was not sent %q:\n%s", want, transcript)
		}
	}
}

func TestMailThatCannotBeHandedOverIsAnError(t *testing.T) {
	listener, _ := net.Listen("tcp", "127.0.0.1:0")
	_, port, _ := net.SplitHostPort(listener.Addr().String())
	listener.Close()

	email := &mail.Email{From: mail.Addr("from@example.test"), To: []mail.Address{mail.Addr("to@example.test")}, Subject: "x", Text: "x"}
	if err := (SMTP{Host: "127.0.0.1", Port: port}).Send(context.Background(), email); err == nil {
		t.Fatal("a mail nobody took was sent")
	}
}
