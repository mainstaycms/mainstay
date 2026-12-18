use serde_json::{Value, json};

use crate::access::caller::Caller;

pub fn index(caller: &Caller) -> Value {
    let descriptions: Vec<Value> = caller.readables().map(|readable| readable.description()).collect();

    json!({ "data": descriptions })
}

pub fn show(caller: &Caller, handle: &str) -> laravel::Result<Value> {
    Ok(caller.read(caller.declared_type(handle)?)?.description())
}
