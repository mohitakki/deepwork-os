//! Input DTOs for IPC commands (frontend → Rust). Output types are the core
//! entities / port rows, which already derive `TS`.

use serde::Deserialize;
use ts_rs::TS;

use crate::core::entities::{BlockKind, Schedule, ScheduleBlock};
use crate::infrastructure::db::new_id;

/// A block as drafted in the editor (id optional for new blocks).
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct BlockDraft {
    #[ts(optional)]
    pub id: Option<String>,
    pub label: String,
    pub kind: BlockKind,
    pub start_minute: i32,
    pub end_minute: i32,
    pub enforce: bool,
    #[ts(optional)]
    pub intent: Option<String>,
}

/// A schedule as drafted in the editor.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct ScheduleDraft {
    #[ts(optional)]
    pub id: Option<String>,
    pub name: String,
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(optional)]
    pub color: Option<String>,
    pub blocks: Vec<BlockDraft>,
}

impl ScheduleDraft {
    /// Materialize a [`Schedule`], minting ids for any new entities.
    pub fn into_schedule(self, user_id: &str, is_active: bool) -> Schedule {
        let schedule_id = self.id.unwrap_or_else(new_id);
        let blocks = self
            .blocks
            .into_iter()
            .enumerate()
            .map(|(i, b)| ScheduleBlock {
                id: b.id.unwrap_or_else(new_id),
                schedule_id: schedule_id.clone(),
                label: b.label,
                kind: b.kind,
                start_minute: b.start_minute,
                end_minute: b.end_minute,
                enforce: b.enforce,
                intent: b.intent,
                sort_order: i as i32,
            })
            .collect();
        Schedule {
            id: schedule_id,
            user_id: user_id.to_string(),
            name: self.name,
            description: self.description,
            is_template: false,
            is_active,
            color: self.color,
            blocks,
        }
    }
}

/// Settings payload (subset relevant to Phase 1).
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../src/ipc/generated/")]
pub struct SettingsPatch {
    #[ts(optional)]
    pub blocklist: Option<Vec<String>>,
    #[ts(optional)]
    pub app_blocklist: Option<Vec<String>>,
    #[ts(optional)]
    pub notifications_enabled: Option<bool>,
    #[ts(optional)]
    pub enforcement_on: Option<bool>,
    #[ts(optional)]
    pub autostart_on: Option<bool>,
}
