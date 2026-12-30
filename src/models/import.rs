use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    Pending,
    Processing,
    Completed,
    Failed,
}

#[model]
pub struct Import {
    pub id: i64,
    pub supplier: String,
    pub file_name: String,
    #[serde(skip)]
    pub file_path: String,
    pub status: ImportStatus,
    #[default]
    pub total_rows: i64,
    #[default]
    pub rejected_rows: i64,
    pub error: Option<String>,
    #[serde(skip)]
    pub report_path: Option<String>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Import {
    pub fn is_finished(&self) -> bool {
        matches!(self.status, ImportStatus::Completed | ImportStatus::Failed)
    }

    /// Whether a later upload for the same supplier has begun, so this one would put old prices back.
    pub async fn is_superseded(&self) -> laravel::Result<bool> {
        Import::query()
            .filter(Import::supplier.eq(&self.supplier) & Import::id.gt(self.id) & Import::started_at.is_not_null())
            .exists()
            .await
    }
}
