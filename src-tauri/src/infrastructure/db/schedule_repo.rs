//! SQLite implementation of [`ScheduleRepository`].

use async_trait::async_trait;
use sqlx::{Row, SqlitePool};

use super::{map_sqlx, new_id, now_iso, to_bool, to_int};
use crate::application::error::{AppError, AppResult};
use crate::application::ports::{ScheduleRepository, WeeklyTemplate};
use crate::core::entities::{
    resolve_schedule_id, BlockKind, Schedule, ScheduleBlock, ScheduleResolutionInput,
};
use crate::core::time::Weekday;

/// SQLite-backed schedule repository.
pub struct SqliteScheduleRepo {
    pool: SqlitePool,
}

impl SqliteScheduleRepo {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    async fn load_blocks(&self, schedule_id: &str) -> AppResult<Vec<ScheduleBlock>> {
        let rows = sqlx::query(
            "SELECT id, schedule_id, label, kind, start_minute, end_minute, enforce, intent, sort_order
             FROM schedule_blocks WHERE schedule_id = ? ORDER BY start_minute, sort_order",
        )
        .bind(schedule_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let mut blocks = Vec::with_capacity(rows.len());
        for r in rows {
            let kind_str: String = r.get("kind");
            blocks.push(ScheduleBlock {
                id: r.get("id"),
                schedule_id: r.get("schedule_id"),
                label: r.get("label"),
                kind: BlockKind::parse(&kind_str)?,
                start_minute: r.get::<i64, _>("start_minute") as i32,
                end_minute: r.get::<i64, _>("end_minute") as i32,
                enforce: to_bool(r.get::<i64, _>("enforce")),
                intent: r.get("intent"),
                sort_order: r.get::<i64, _>("sort_order") as i32,
            });
        }
        Ok(blocks)
    }

    async fn load_schedule(&self, id: &str) -> AppResult<Option<Schedule>> {
        let row = sqlx::query(
            "SELECT id, user_id, name, description, is_template, is_active, color
             FROM schedules WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        let Some(r) = row else { return Ok(None) };
        let blocks = self.load_blocks(id).await?;
        Ok(Some(Schedule {
            id: r.get("id"),
            user_id: r.get("user_id"),
            name: r.get("name"),
            description: r.get("description"),
            is_template: to_bool(r.get::<i64, _>("is_template")),
            is_active: to_bool(r.get::<i64, _>("is_active")),
            color: r.get("color"),
            blocks,
        }))
    }
}

fn weekday_column(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "mon_schedule_id",
        Weekday::Tuesday => "tue_schedule_id",
        Weekday::Wednesday => "wed_schedule_id",
        Weekday::Thursday => "thu_schedule_id",
        Weekday::Friday => "fri_schedule_id",
        Weekday::Saturday => "sat_schedule_id",
        Weekday::Sunday => "sun_schedule_id",
    }
}

#[async_trait]
impl ScheduleRepository for SqliteScheduleRepo {
    async fn list(&self, user_id: &str) -> AppResult<Vec<Schedule>> {
        let ids = sqlx::query("SELECT id FROM schedules WHERE user_id = ? ORDER BY created_at")
            .bind(user_id)
            .fetch_all(&self.pool)
            .await
            .map_err(map_sqlx)?;
        let mut out = Vec::with_capacity(ids.len());
        for r in ids {
            let id: String = r.get("id");
            if let Some(s) = self.load_schedule(&id).await? {
                out.push(s);
            }
        }
        Ok(out)
    }

    async fn get(&self, id: &str) -> AppResult<Option<Schedule>> {
        self.load_schedule(id).await
    }

    async fn get_active(&self, user_id: &str) -> AppResult<Option<Schedule>> {
        let row =
            sqlx::query("SELECT id FROM schedules WHERE user_id = ? AND is_active = 1 LIMIT 1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_sqlx)?;
        match row {
            Some(r) => self.load_schedule(&r.get::<String, _>("id")).await,
            None => Ok(None),
        }
    }

    async fn resolve_for_weekday(
        &self,
        user_id: &str,
        weekday: Weekday,
    ) -> AppResult<Option<Schedule>> {
        // 1. Active weekly-template assignment for the weekday.
        // `col` comes from the fixed `weekday_column` whitelist, so it is safe to
        // interpolate; sqlx still requires an explicit assertion.
        let col = weekday_column(weekday);
        let sql = format!(
            "SELECT {col} AS sid FROM weekly_templates WHERE user_id = ? AND is_active = 1 LIMIT 1"
        );
        let tmpl = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_sqlx)?;
        let weekly_template_schedule_id = tmpl.and_then(|r| r.get::<Option<String>, _>("sid"));

        // 2. Matching recurrence rows (priority-ranked).
        let bit = weekday.bit() as i64;
        let rec_rows = sqlx::query(
            "SELECT r.schedule_id AS sid, r.priority AS prio
             FROM schedule_recurrence r JOIN schedules s ON s.id = r.schedule_id
             WHERE s.user_id = ? AND (r.weekday_mask & ?) != 0",
        )
        .bind(user_id)
        .bind(bit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx)?;
        let matching_recurrences = rec_rows
            .into_iter()
            .map(|r| (r.get::<String, _>("sid"), r.get::<i64, _>("prio") as i32))
            .collect();

        // 3. The single active schedule.
        let active =
            sqlx::query("SELECT id FROM schedules WHERE user_id = ? AND is_active = 1 LIMIT 1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(map_sqlx)?;
        let active_schedule_id = active.map(|r| r.get::<String, _>("id"));

        let input = ScheduleResolutionInput {
            weekly_template_schedule_id,
            matching_recurrences,
            active_schedule_id,
        };
        match resolve_schedule_id(weekday, &input) {
            Some(id) => self.load_schedule(&id).await,
            None => Ok(None),
        }
    }

    async fn save(&self, schedule: &Schedule) -> AppResult<()> {
        let now = now_iso();
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;

        sqlx::query(
            "INSERT INTO schedules (id, user_id, name, description, is_template, is_active, color, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                is_template = excluded.is_template,
                is_active = excluded.is_active,
                color = excluded.color,
                updated_at = excluded.updated_at",
        )
        .bind(&schedule.id)
        .bind(&schedule.user_id)
        .bind(&schedule.name)
        .bind(&schedule.description)
        .bind(to_int(schedule.is_template))
        .bind(to_int(schedule.is_active))
        .bind(&schedule.color)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;

        // Replace blocks wholesale (the Schedule carries the full set).
        sqlx::query("DELETE FROM schedule_blocks WHERE schedule_id = ?")
            .bind(&schedule.id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;

        for b in &schedule.blocks {
            sqlx::query(
                "INSERT INTO schedule_blocks
                    (id, schedule_id, label, kind, start_minute, end_minute, enforce, intent, sort_order, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&b.id)
            .bind(&schedule.id)
            .bind(&b.label)
            .bind(b.kind.as_str())
            .bind(b.start_minute as i64)
            .bind(b.end_minute as i64)
            .bind(to_int(b.enforce))
            .bind(&b.intent)
            .bind(b.sort_order as i64)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        }

        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    async fn delete(&self, id: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM schedules WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    async fn duplicate(&self, id: &str) -> AppResult<Schedule> {
        let original = self
            .load_schedule(id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("schedule {id}")))?;

        let new_schedule_id = new_id();
        let blocks = original
            .blocks
            .iter()
            .map(|b| ScheduleBlock {
                id: new_id(),
                schedule_id: new_schedule_id.clone(),
                ..b.clone()
            })
            .collect();

        let copy = Schedule {
            id: new_schedule_id,
            user_id: original.user_id.clone(),
            name: format!("{} (copy)", original.name),
            description: original.description.clone(),
            is_template: original.is_template,
            is_active: false,
            color: original.color.clone(),
            blocks,
        };
        self.save(&copy).await?;
        Ok(copy)
    }

    async fn set_active(&self, user_id: &str, id: &str) -> AppResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        sqlx::query("UPDATE schedules SET is_active = 0 WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        sqlx::query("UPDATE schedules SET is_active = 1 WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }

    async fn delete_block(&self, block_id: &str) -> AppResult<()> {
        sqlx::query("DELETE FROM schedule_blocks WHERE id = ?")
            .bind(block_id)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    async fn weekly_template_get(&self, user_id: &str) -> AppResult<Option<WeeklyTemplate>> {
        let row = sqlx::query(
            "SELECT id, name, mon_schedule_id, tue_schedule_id, wed_schedule_id, thu_schedule_id,
                    fri_schedule_id, sat_schedule_id, sun_schedule_id, is_active
             FROM weekly_templates WHERE user_id = ? AND is_active = 1 LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;

        Ok(row.map(|r| WeeklyTemplate {
            id: r.get("id"),
            name: r.get("name"),
            days: [
                r.get("mon_schedule_id"),
                r.get("tue_schedule_id"),
                r.get("wed_schedule_id"),
                r.get("thu_schedule_id"),
                r.get("fri_schedule_id"),
                r.get("sat_schedule_id"),
                r.get("sun_schedule_id"),
            ],
            is_active: to_bool(r.get::<i64, _>("is_active")),
        }))
    }

    async fn weekly_template_set(&self, user_id: &str, template: &WeeklyTemplate) -> AppResult<()> {
        let now = now_iso();
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        if template.is_active {
            sqlx::query("UPDATE weekly_templates SET is_active = 0 WHERE user_id = ?")
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx)?;
        }
        sqlx::query(
            "INSERT INTO weekly_templates
                (id, user_id, name, mon_schedule_id, tue_schedule_id, wed_schedule_id, thu_schedule_id,
                 fri_schedule_id, sat_schedule_id, sun_schedule_id, is_active, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                mon_schedule_id = excluded.mon_schedule_id,
                tue_schedule_id = excluded.tue_schedule_id,
                wed_schedule_id = excluded.wed_schedule_id,
                thu_schedule_id = excluded.thu_schedule_id,
                fri_schedule_id = excluded.fri_schedule_id,
                sat_schedule_id = excluded.sat_schedule_id,
                sun_schedule_id = excluded.sun_schedule_id,
                is_active = excluded.is_active,
                updated_at = excluded.updated_at",
        )
        .bind(&template.id)
        .bind(user_id)
        .bind(&template.name)
        .bind(&template.days[0])
        .bind(&template.days[1])
        .bind(&template.days[2])
        .bind(&template.days[3])
        .bind(&template.days[4])
        .bind(&template.days[5])
        .bind(&template.days[6])
        .bind(to_int(template.is_active))
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(())
    }
}
