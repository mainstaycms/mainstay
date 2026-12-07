use laravel::prelude::*;
use serde_json::{Value, json};

use crate::content::store::declared_type;
use crate::models::EntryType;

pub async fn index() -> laravel::Result<Json<Value>> {
    let descriptions: Vec<Value> = EntryType::in_declaration_order()
        .await?
        .iter()
        .map(|entry_type| entry_type.declaration().description())
        .collect();

    Ok(Json(json!({ "data": descriptions })))
}

pub async fn show(Params(handle): Params<String>) -> laravel::Result<Json<Value>> {
    let declaration = declared_type(&handle).await?;

    Ok(Json(declaration.description()))
}
