//! The built app serving with `RUST_MIN_STACK` unset: the other tests run with the variable
//! `.cargo/config.toml` sets, so they can't show that the app asks for its threads' stack itself.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use laravel::crypt::{Cipher, Encrypter};

const ADMIN: &str = "mst_FakeTestTokenAdmin000000000000000000000000000000";
/// The most quotes that fit in each other.
const DEEPEST_QUOTES: usize = 1021;

fn mainstay(arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mainstay"));
    command
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("RUST_MIN_STACK")
        .env("APP_ENV", "local")
        .env("APP_KEY", Encrypter::generate_key(Cipher::Aes256Cbc))
        .env("MAINSTAY_LOCALES", "en,nl")
        .env("MAINSTAY_SEED_FILE", "../../contract/fixtures/seed.json")
        .env(
            "DATABASE_URL",
            format!("sqlite://{}/server_stack.sqlite?mode=rwc", env!("CARGO_TARGET_TMPDIR")),
        );

    command
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn connected(port: u16) -> TcpStream {
    for _ in 0..600 {
        if let Ok(stream) = TcpStream::connect(("127.0.0.1", port)) {
            return stream;
        }
        thread::sleep(Duration::from_millis(100));
    }

    panic!("the server never listened on {port}");
}

#[test]
fn the_served_app_takes_the_deepest_document() {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        let status = mainstay(&[command]).stdout(Stdio::null()).status();
        assert!(status.expect("the app runs").success(), "{command}");
    }

    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    let _server = Server(
        mainstay(&["serve", "--port", &port.to_string()])
            .stdout(Stdio::null())
            .spawn()
            .expect("the app serves"),
    );

    let document = format!(
        r#"{{"type":"doc","content":[{}{{"type":"paragraph"}}{}]}}"#,
        r#"{"type":"blockquote","content":["#.repeat(DEEPEST_QUOTES),
        "]}".repeat(DEEPEST_QUOTES),
    );
    let body = format!(r#"{{"data":{{"title":"t","lede":{document}}}}}"#);
    let mut stream = connected(port);
    write!(
        stream,
        "POST /api/mainstay/entries/essay HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Authorization: Bearer {ADMIN}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .expect("the request is sent");

    let mut response = String::new();
    // A server that overflowed its stack is gone, and the connection with it.
    let read = stream.read_to_string(&mut response);

    assert!(response.starts_with("HTTP/1.1 201"), "{read:?}: {response:.200}");
}
