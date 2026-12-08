use laravel::prelude::*;
use serde_json::{Value, json};

use crate::access::caller::Caller;

pub const APP_NAME: &str = "mainstay";

// The caller changes nothing here; taking it refuses a token that is not stored.
pub async fn show(_caller: Caller) -> Json<Value> {
    Json(json!({ "name": APP_NAME, "version": env!("CARGO_PKG_VERSION") }))
}
