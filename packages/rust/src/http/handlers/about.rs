use laravel::prelude::*;
use serde_json::{Value, json};

pub const APP_NAME: &str = "mainstay";

pub async fn show() -> Json<Value> {
    Json(json!({ "name": APP_NAME, "version": env!("CARGO_PKG_VERSION") }))
}
