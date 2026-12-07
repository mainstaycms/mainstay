use laravel::db::Json;
use laravel::model::model;

use crate::content::field::FieldDeclaration;
use crate::content::type_declaration::TypeDeclaration;

#[model]
pub struct EntryType {
    #[key]
    pub handle: String,
    pub label: String,
    pub position: i32,
    pub fields: Json<Vec<FieldDeclaration>>,
}

impl EntryType {
    /// Every declared type, in declaration order.
    pub async fn in_declaration_order() -> laravel::Result<Vec<Self>> {
        Self::query().order_by(Self::position.asc()).get().await
    }

    pub fn declaration(&self) -> TypeDeclaration {
        TypeDeclaration {
            handle: self.handle.clone(),
            label: self.label.clone(),
            fields: self.fields.0.clone(),
        }
    }
}
