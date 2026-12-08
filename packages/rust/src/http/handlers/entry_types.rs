use laravel::prelude::*;
use serde_json::{Value, json};

use crate::access::caller::Caller;
use crate::content::{self, declared_type};

pub async fn index(caller: Caller) -> Json<Value> {
    let descriptions: Vec<Value> = content::types()
        .iter()
        .filter_map(|content_type| caller.readable(content_type))
        .map(|readable| readable.description())
        .collect();

    Json(json!({ "data": descriptions }))
}

pub async fn show(Params(handle): Params<String>, caller: Caller) -> laravel::Result<Json<Value>> {
    Ok(Json(caller.read(declared_type(&handle)?)?.description()))
}
