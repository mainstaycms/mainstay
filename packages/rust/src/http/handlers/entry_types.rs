use laravel::prelude::*;
use serde_json::{Value, json};

use crate::content::content_type::ContentType;
use crate::content::{self, declared_type};

pub async fn index() -> Json<Value> {
    let descriptions: Vec<Value> = content::types().iter().map(ContentType::description).collect();

    Json(json!({ "data": descriptions }))
}

pub async fn show(Params(handle): Params<String>) -> laravel::Result<Json<Value>> {
    Ok(Json(declared_type(&handle)?.description()))
}
