use laravel::prelude::*;
use serde_json::Value;

use crate::access::caller::Caller;
use crate::operations::entry_types;

pub async fn index(caller: Caller) -> Json<Value> {
    Json(entry_types::index(&caller))
}

pub async fn show(Params(handle): Params<String>, caller: Caller) -> laravel::Result<Json<Value>> {
    Ok(Json(entry_types::show(&caller, &handle)?))
}
