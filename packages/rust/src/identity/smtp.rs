//! A plain SMTP transport: one connection to one server, no STARTTLS and no AUTH, run on the blocking pool with
//! timeouts. Production needs both of those; this is for a relay on the same host or network and for the suite.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use laravel::mail::{Email, SentMessage, Transport};

const TIMEOUT: Duration = Duration::from_secs(10);
/// A reply line longer than this, or more of them than `MOST_REPLY_LINES`, is not an SMTP server's.
const LONGEST_REPLY_LINE: u64 = 1024;
const MOST_REPLY_LINES: usize = 64;
const MOST_MESSAGE_BYTES: usize = 10 * 1024 * 1024;

pub struct Smtp {
    pub host: String,
    pub port: u16,
}

impl Transport for Smtp {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let message = email.to_mime().await?;
        let sender = envelope_address(email.from().email())?;
        let recipients = email
            .to()
            .iter()
            .chain(email.cc())
            .chain(email.bcc())
            .map(|address| envelope_address(address.email()))
            .collect::<laravel::Result<Vec<_>>>()?;
        let (host, port) = (self.host.clone(), self.port);

        laravel::task::spawn_blocking(move || deliver(&host, port, &sender, &recipients, &message)).await??;

        Ok(SentMessage::default())
    }
}

/// An address that goes into a command line: no angle brackets, spaces or line breaks, so it cannot end the
/// command and start another.
fn envelope_address(address: &str) -> laravel::Result<String> {
    let is_plain = !address.is_empty()
        && address
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !b"<>".contains(&byte));

    if !is_plain {
        return Err(laravel::Error::msg("an address can't go in an SMTP command"));
    }

    Ok(address.to_owned())
}

fn deliver(host: &str, port: u16, sender: &str, recipients: &[String], message: &[u8]) -> laravel::Result<()> {
    if message.len() > MOST_MESSAGE_BYTES {
        return Err(laravel::Error::msg("the message is too large to send"));
    }

    let address = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| laravel::Error::msg("the mail server has no address"))?;
    let stream = TcpStream::connect_timeout(&address, TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;

    expect(&mut reader, 220)?;
    command(&mut writer, &mut reader, "EHLO localhost", 250)?;
    command(&mut writer, &mut reader, &format!("MAIL FROM:<{sender}>"), 250)?;

    for recipient in recipients {
        command(&mut writer, &mut reader, &format!("RCPT TO:<{recipient}>"), 250)?;
    }

    command(&mut writer, &mut reader, "DATA", 354)?;
    writer.write_all(&dot_stuffed(message))?;
    expect(&mut reader, 250)?;
    // The mail is taken; a server that fails to say goodbye has not lost it.
    let _ = command(&mut writer, &mut reader, "QUIT", 221);

    Ok(())
}

fn command(writer: &mut impl Write, reader: &mut impl BufRead, line: &str, wanted: u16) -> laravel::Result<()> {
    writer.write_all(format!("{line}\r\n").as_bytes())?;

    expect(reader, wanted)
}

/// Reads one reply, however many lines it has, and checks its code. Its text is never logged: a server's words
/// could echo what was sent.
fn expect(reader: &mut impl BufRead, wanted: u16) -> laravel::Result<()> {
    for _ in 0..MOST_REPLY_LINES {
        let mut line = String::new();

        if reader.by_ref().take(LONGEST_REPLY_LINE).read_line(&mut line)? == 0 {
            return Err(laravel::Error::msg("the mail server hung up"));
        }

        let (code, is_last) =
            reply_of(&line).ok_or_else(|| laravel::Error::msg("the mail server did not speak SMTP"))?;

        if code != wanted {
            return Err(laravel::Error::msg(format!(
                "the mail server answered {code}, not {wanted}"
            )));
        }

        if is_last {
            return Ok(());
        }
    }

    Err(laravel::Error::msg("the mail server's reply never ended"))
}

/// The code of a reply line, and whether it is the reply's last (`250 ` rather than `250-`).
fn reply_of(line: &str) -> Option<(u16, bool)> {
    let bytes = line.as_bytes();
    let code = line
        .get(..3)?
        .parse::<u16>()
        .ok()
        .filter(|_| bytes[..3].iter().all(u8::is_ascii_digit))?;

    match bytes.get(3) {
        Some(b'-') => Some((code, false)),
        Some(b' ' | b'\r' | b'\n') | None => Some((code, true)),
        _ => None,
    }
}

/// The message as DATA carries it: lines end in CRLF, a line that begins with a dot gets another, and a lone dot
/// ends it.
fn dot_stuffed(message: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(message.len() + 16);
    let mut at_line_start = true;
    let mut previous = 0u8;

    for &byte in message {
        if byte == b'\n' && previous != b'\r' {
            out.push(b'\r');
        }

        if at_line_start && byte == b'.' {
            out.push(b'.');
        }

        out.push(byte);
        at_line_start = byte == b'\n';
        previous = byte;
    }

    if !out.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }

    out.extend_from_slice(b".\r\n");

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_line_gives_its_code_and_whether_it_ends_the_reply() {
        assert_eq!(reply_of("250-SIZE 100\r\n"), Some((250, false)));
        assert_eq!(reply_of("250 ok\r\n"), Some((250, true)));
        assert_eq!(reply_of("354\r\n"), Some((354, true)));
        for bad in ["", "25", "abc ok", "250x", "+50 ok", "-50 ok"] {
            assert_eq!(reply_of(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn data_is_crlf_dot_stuffed_and_ended_by_a_lone_dot() {
        assert_eq!(dot_stuffed(b"a\n.b\r\n..\n"), b"a\r\n..b\r\n...\r\n.\r\n");
        assert_eq!(dot_stuffed(b"no end"), b"no end\r\n.\r\n");
        assert_eq!(dot_stuffed(b""), b"\r\n.\r\n");
    }

    #[test]
    fn an_address_that_could_end_a_command_is_refused() {
        assert!(envelope_address("a@example.test").is_ok());
        for bad in [
            "",
            "a b@example.test",
            "a>\r\nRSET@example.test",
            "<a@example.test>",
            "é@example.test",
        ] {
            assert!(envelope_address(bad).is_err(), "{bad:?}");
        }
    }
}
