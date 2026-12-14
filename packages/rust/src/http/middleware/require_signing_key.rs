use std::sync::Arc;

use laravel::config::app::App;
use laravel::crypt::Encrypter;
use laravel::http::{Middleware, Next, Request, Response};

/// Signed media addresses are only as good as the key that signs them.
const SIGNING_KEY_BYTES: usize = 32;

/// Refuses every request of an app without a usable `APP_KEY`, before anything is read or written:
/// a write would otherwise be stored and then fail to sign what it answers. Commands run, so
/// `key:generate` can make one.
pub struct RequireSigningKey {
    refusal: Option<Arc<str>>,
}

impl RequireSigningKey {
    pub fn new(app: &App) -> Self {
        let refusal = (!is_usable(app)).then(|| {
            format!(
                "APP_KEY and APP_PREVIOUS_KEYS must each be {SIGNING_KEY_BYTES} random bytes: \
                 run `cargo run -- key:generate`"
            )
            .into()
        });

        Self { refusal }
    }
}

impl Middleware for RequireSigningKey {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(refusal) = &self.refusal {
            return Err(laravel::Error::msg(refusal.to_string()));
        }

        Ok(next.run(request).await)
    }
}

/// The encrypter holds the key and every previous one, which still verifies, to the cipher's length.
fn is_usable(app: &App) -> bool {
    app.cipher.key_size() >= SIGNING_KEY_BYTES && Encrypter::from_config(app).is_ok()
}

#[cfg(test)]
mod tests {
    use laravel::crypt::Cipher;

    use super::*;

    #[test]
    fn only_keys_of_256_bits_are_usable() {
        let app = |key: &str, cipher| App {
            key: Some(key.to_owned()),
            cipher,
            ..App::default()
        };
        let full = Encrypter::generate_key(Cipher::Aes256Cbc);
        let half = Encrypter::generate_key(Cipher::Aes128Cbc);
        let with_previous = App {
            previous_keys: vec![half.clone()],
            ..app(&full, Cipher::Aes256Cbc)
        };

        assert!(is_usable(&app(&full, Cipher::Aes256Cbc)));
        for weak in [
            App::default(),
            app("short", Cipher::Aes256Cbc),
            app(&half, Cipher::Aes128Cbc),
            with_previous,
        ] {
            assert!(!is_usable(&weak));
        }
    }
}
