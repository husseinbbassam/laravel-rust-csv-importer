use laravel::model::model;
use laravel::numeric::Decimal;
use laravel::time::Timestamp;

#[model]
pub struct Product {
    pub id: i64,
    pub supplier: String,
    pub sku: String,
    pub name: String,
    pub price: Decimal,
    pub currency: String,
    pub stock: i32,
    pub barcode: Option<String>,
    pub import_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
