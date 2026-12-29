use crate::network::monitor::AdapterDelta;
use chrono::{Datelike, Duration, Local, NaiveDate, Timelike};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default)]
pub struct UsageTotals {
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

impl UsageTotals {
    pub fn total_bytes(&self) -> u64 {
        self.upload_bytes.saturating_add(self.download_bytes)
    }
}

#[derive(Debug, Clone, Default)]
pub struct UsageSummary {
    pub today: UsageTotals,
    pub week: UsageTotals,
    pub month: UsageTotals,
    pub year: UsageTotals,
    pub all_time: UsageTotals,
}

#[derive(Debug, Clone)]
pub struct HourlyRecord {
    pub hour: u32,
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DailyRecord {
    pub date: String,
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct MonthlyRecord {
    pub month: String, // YYYY-MM
    pub upload_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SpeedTestRecord {
    #[allow(dead_code)]
    pub id: i64,
    pub timestamp: String, // YYYY-MM-DD HH:MM:SS
    pub download_mbps: f64,
    pub upload_mbps: f64,
    pub ping_ms: f64,
    pub jitter_ms: f64,
    pub packet_loss_pct: Option<f64>,
    pub server_name: String,
    pub server_location: String,
    pub adapter_name: String,
    pub duration_secs: f64,
}

#[derive(Debug, Default)]
struct PendingEntry {
    adapter_name: String,
    upload_bytes: u64,
    download_bytes: u64,
}

pub struct UsageDatabase {
    conn: Connection,
    /// Pending batched deltas keyed by (date_str, hour, adapter_id)
    pending: HashMap<(String, u32, String), PendingEntry>,
    last_date: String,
}

impl UsageDatabase {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path).map_err(|e| format!("Failed to open SQLite DB: {e}"))?;
        Self::init_connection(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn =
            Connection::open_in_memory().map_err(|e| format!("Failed to open memory DB: {e}"))?;
        Self::init_connection(conn)
    }

    fn init_connection(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 3000;

            CREATE TABLE IF NOT EXISTS daily_usage (
                date TEXT NOT NULL,
                adapter_id TEXT NOT NULL,
                adapter_name TEXT NOT NULL DEFAULT '',
                upload_bytes INTEGER NOT NULL DEFAULT 0,
                download_bytes INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (date, adapter_id)
            );

            CREATE TABLE IF NOT EXISTS hourly_usage (
                date TEXT NOT NULL,
                hour INTEGER NOT NULL,
                adapter_id TEXT NOT NULL,
                upload_bytes INTEGER NOT NULL DEFAULT 0,
                download_bytes INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (date, hour, adapter_id)
            );

            CREATE INDEX IF NOT EXISTS idx_daily_date ON daily_usage(date);
            CREATE INDEX IF NOT EXISTS idx_hourly_date ON hourly_usage(date);

            CREATE TABLE IF NOT EXISTS speed_tests (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                download_mbps REAL NOT NULL,
                upload_mbps REAL NOT NULL,
                ping_ms REAL NOT NULL,
                jitter_ms REAL NOT NULL,
                packet_loss_pct REAL,
                server_name TEXT NOT NULL,
                server_location TEXT NOT NULL,
                adapter_name TEXT NOT NULL,
                duration_secs REAL NOT NULL DEFAULT 0.0
            );
            CREATE INDEX IF NOT EXISTS idx_speed_tests_ts ON speed_tests(timestamp);
            ",
        )
        .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        let today = Local::now().format("%Y-%m-%d").to_string();
        Ok(Self {
            conn,
            pending: HashMap::new(),
            last_date: today,
        })
    }

    /// Accumulate byte deltas in memory. Automatically flushes if the calendar day rolled over
    /// at midnight so daily statistics reset cleanly.
    pub fn record_deltas(&mut self, deltas: &[AdapterDelta]) {
        let now = Local::now();
        let date_str = now.format("%Y-%m-%d").to_string();
        let hour = now.hour();

        if date_str != self.last_date {
            let _ = self.flush();
            self.last_date = date_str.clone();
        }

        for d in deltas {
            if d.upload_bytes == 0 && d.download_bytes == 0 {
                continue;
            }
            let key = (date_str.clone(), hour, d.adapter_id.clone());
            let entry = self.pending.entry(key).or_default();
            entry.adapter_name = d.adapter_name.clone();
            entry.upload_bytes = entry.upload_bytes.saturating_add(d.upload_bytes);
            entry.download_bytes = entry.download_bytes.saturating_add(d.download_bytes);
        }
    }

    /// Flush all buffered usage deltas into SQLite in a single transaction.
    pub fn flush(&mut self) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }

        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Failed to begin transaction: {e}"))?;

        {
            let mut daily_stmt = tx
                .prepare_cached(
                    "INSERT INTO daily_usage (date, adapter_id, adapter_name, upload_bytes, download_bytes)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(date, adapter_id) DO UPDATE SET
                        adapter_name = excluded.adapter_name,
                        upload_bytes = daily_usage.upload_bytes + excluded.upload_bytes,
                        download_bytes = daily_usage.download_bytes + excluded.download_bytes",
                )
                .map_err(|e| format!("Prepare daily upsert failed: {e}"))?;

            let mut hourly_stmt = tx
                .prepare_cached(
                    "INSERT INTO hourly_usage (date, hour, adapter_id, upload_bytes, download_bytes)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(date, hour, adapter_id) DO UPDATE SET
                        upload_bytes = hourly_usage.upload_bytes + excluded.upload_bytes,
                        download_bytes = hourly_usage.download_bytes + excluded.download_bytes",
                )
                .map_err(|e| format!("Prepare hourly upsert failed: {e}"))?;

            for ((date, hour, adapter_id), entry) in self.pending.drain() {
                daily_stmt
                    .execute(params![
                        date,
                        adapter_id,
                        entry.adapter_name,
                        entry.upload_bytes as i64,
                        entry.download_bytes as i64
                    ])
                    .map_err(|e| format!("Daily upsert failed: {e}"))?;

                hourly_stmt
                    .execute(params![
                        date,
                        hour as i64,
                        adapter_id,
                        entry.upload_bytes as i64,
                        entry.download_bytes as i64
                    ])
                    .map_err(|e| format!("Hourly upsert failed: {e}"))?;
            }
        }

        tx.commit()
            .map_err(|e| format!("Failed to commit usage flush: {e}"))?;
        Ok(())
    }

    /// Query summary totals for today, last 7 days (week), current month, current year, and all-time.
    pub fn query_summary(&self, adapter_id: Option<&str>) -> UsageSummary {
        let now = Local::now().date_naive();
        let today_str = now.format("%Y-%m-%d").to_string();
        let week_start = (now - Duration::days(6)).format("%Y-%m-%d").to_string();
        let month_start = NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
            .unwrap_or(now)
            .format("%Y-%m-%d")
            .to_string();
        let year_start = NaiveDate::from_ymd_opt(now.year(), 1, 1)
            .unwrap_or(now)
            .format("%Y-%m-%d")
            .to_string();

        UsageSummary {
            today: self.sum_since(&today_str, adapter_id),
            week: self.sum_since(&week_start, adapter_id),
            month: self.sum_since(&month_start, adapter_id),
            year: self.sum_since(&year_start, adapter_id),
            all_time: self.sum_since("0000-01-01", adapter_id),
        }
    }

    fn sum_since(&self, start_date: &str, adapter_id: Option<&str>) -> UsageTotals {
        let adapter_filter = adapter_id.filter(|s| !s.is_empty());
        let res = match adapter_filter {
            Some(aid) => self.conn.query_row(
                "SELECT COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                 FROM daily_usage WHERE date >= ?1 AND adapter_id = ?2",
                params![start_date, aid],
                |row| {
                    Ok(UsageTotals {
                        upload_bytes: row.get::<_, i64>(0)?.max(0) as u64,
                        download_bytes: row.get::<_, i64>(1)?.max(0) as u64,
                    })
                },
            ),
            None => self.conn.query_row(
                "SELECT COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                 FROM daily_usage WHERE date >= ?1",
                params![start_date],
                |row| {
                    Ok(UsageTotals {
                        upload_bytes: row.get::<_, i64>(0)?.max(0) as u64,
                        download_bytes: row.get::<_, i64>(1)?.max(0) as u64,
                    })
                },
            ),
        };
        res.unwrap_or_default()
    }

    /// Return all 24 hours (0..23) for the given `YYYY-MM-DD` date.
    pub fn query_hourly(&self, date: &str, adapter_id: Option<&str>) -> Vec<HourlyRecord> {
        let mut hours: Vec<HourlyRecord> = (0..24)
            .map(|h| HourlyRecord {
                hour: h,
                upload_bytes: 0,
                download_bytes: 0,
            })
            .collect();

        let adapter_filter = adapter_id.filter(|s| !s.is_empty());
        let query_result: Result<(), rusqlite::Error> = match adapter_filter {
            Some(aid) => {
                let mut stmt = match self.conn.prepare(
                    "SELECT hour, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM hourly_usage WHERE date = ?1 AND adapter_id = ?2 GROUP BY hour",
                ) {
                    Ok(s) => s,
                    Err(_) => return hours,
                };
                let rows = stmt.query_map(params![date, aid], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
                });
                if let Ok(iter) = rows {
                    for item in iter.flatten() {
                        if let Some(slot) = hours.get_mut(item.0 as usize) {
                            slot.upload_bytes = item.1.max(0) as u64;
                            slot.download_bytes = item.2.max(0) as u64;
                        }
                    }
                }
                Ok(())
            }
            None => {
                let mut stmt = match self.conn.prepare(
                    "SELECT hour, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM hourly_usage WHERE date = ?1 GROUP BY hour",
                ) {
                    Ok(s) => s,
                    Err(_) => return hours,
                };
                let rows = stmt.query_map(params![date], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
                });
                if let Ok(iter) = rows {
                    for item in iter.flatten() {
                        if let Some(slot) = hours.get_mut(item.0 as usize) {
                            slot.upload_bytes = item.1.max(0) as u64;
                            slot.download_bytes = item.2.max(0) as u64;
                        }
                    }
                }
                Ok(())
            }
        };
        let _ = query_result;
        hours
    }

    /// Return daily usage for the past `days` days (oldest first, including zero days).
    pub fn query_daily_history(&self, days: i64, adapter_id: Option<&str>) -> Vec<DailyRecord> {
        let today = Local::now().date_naive();
        let start = today - Duration::days((days - 1).max(0));
        let start_str = start.format("%Y-%m-%d").to_string();

        let mut map: HashMap<String, (u64, u64)> = HashMap::new();
        let adapter_filter = adapter_id.filter(|s| !s.is_empty());

        match adapter_filter {
            Some(aid) => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT date, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage WHERE date >= ?1 AND adapter_id = ?2 GROUP BY date ORDER BY date ASC",
                ) {
                    if let Ok(rows) = stmt.query_map(params![start_str, aid], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?.max(0) as u64,
                            r.get::<_, i64>(2)?.max(0) as u64,
                        ))
                    }) {
                        for (d, u, dn) in rows.flatten() {
                            map.insert(d, (u, dn));
                        }
                    }
                }
            }
            None => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT date, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage WHERE date >= ?1 GROUP BY date ORDER BY date ASC",
                ) {
                    if let Ok(rows) = stmt.query_map(params![start_str], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?.max(0) as u64,
                            r.get::<_, i64>(2)?.max(0) as u64,
                        ))
                    }) {
                        for (d, u, dn) in rows.flatten() {
                            map.insert(d, (u, dn));
                        }
                    }
                }
            }
        }

        let mut out = Vec::with_capacity(days as usize);
        for i in 0..days {
            let d = (start + Duration::days(i)).format("%Y-%m-%d").to_string();
            let (u, dn) = map.get(&d).copied().unwrap_or((0, 0));
            out.push(DailyRecord {
                date: d,
                upload_bytes: u,
                download_bytes: dn,
            });
        }
        out
    }

    /// Return monthly aggregated usage records (most recent 12 months, oldest first).
    pub fn query_monthly_history(&self, adapter_id: Option<&str>) -> Vec<MonthlyRecord> {
        let mut out = Vec::new();
        let adapter_filter = adapter_id.filter(|s| !s.is_empty());

        match adapter_filter {
            Some(aid) => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT substr(date, 1, 7) AS ym, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage WHERE adapter_id = ?1 GROUP BY ym ORDER BY ym DESC LIMIT 12",
                ) {
                    if let Ok(rows) = stmt.query_map(params![aid], |r| {
                        Ok(MonthlyRecord {
                            month: r.get::<_, String>(0)?,
                            upload_bytes: r.get::<_, i64>(1)?.max(0) as u64,
                            download_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                        })
                    }) {
                        out.extend(rows.flatten());
                    }
                }
            }
            None => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT substr(date, 1, 7) AS ym, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage GROUP BY ym ORDER BY ym DESC LIMIT 12",
                ) {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok(MonthlyRecord {
                            month: r.get::<_, String>(0)?,
                            upload_bytes: r.get::<_, i64>(1)?.max(0) as u64,
                            download_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                        })
                    }) {
                        out.extend(rows.flatten());
                    }
                }
            }
        }
        out.reverse();
        out
    }

    /// Return all recorded historical daily rows (newest first) for table view & CSV export.
    pub fn query_all_daily_records(&self, adapter_id: Option<&str>) -> Vec<DailyRecord> {
        let mut out = Vec::new();
        let adapter_filter = adapter_id.filter(|s| !s.is_empty());

        match adapter_filter {
            Some(aid) => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT date, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage WHERE adapter_id = ?1 GROUP BY date ORDER BY date DESC",
                ) {
                    if let Ok(rows) = stmt.query_map(params![aid], |r| {
                        Ok(DailyRecord {
                            date: r.get::<_, String>(0)?,
                            upload_bytes: r.get::<_, i64>(1)?.max(0) as u64,
                            download_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                        })
                    }) {
                        out.extend(rows.flatten());
                    }
                }
            }
            None => {
                if let Ok(mut stmt) = self.conn.prepare(
                    "SELECT date, COALESCE(SUM(upload_bytes), 0), COALESCE(SUM(download_bytes), 0)
                     FROM daily_usage GROUP BY date ORDER BY date DESC",
                ) {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok(DailyRecord {
                            date: r.get::<_, String>(0)?,
                            upload_bytes: r.get::<_, i64>(1)?.max(0) as u64,
                            download_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                        })
                    }) {
                        out.extend(rows.flatten());
                    }
                }
            }
        }
        out
    }

    /// Export daily usage history to a CSV file. Returns number of rows exported.
    pub fn export_csv(&self, path: &Path, adapter_id: Option<&str>) -> Result<usize, String> {
        let records = self.query_all_daily_records(adapter_id);
        let mut file =
            File::create(path).map_err(|e| format!("Failed to create CSV file: {e}"))?;

        writeln!(
            file,
            "Date,Upload (Bytes),Download (Bytes),Total (Bytes),Upload (MB),Download (MB),Total (MB)"
        )
        .map_err(|e| format!("Failed to write CSV header: {e}"))?;

        for r in &records {
            let total = r.upload_bytes.saturating_add(r.download_bytes);
            let mb = 1024.0 * 1024.0;
            writeln!(
                file,
                "{},{},{},{},{:.2},{:.2},{:.2}",
                r.date,
                r.upload_bytes,
                r.download_bytes,
                total,
                r.upload_bytes as f64 / mb,
                r.download_bytes as f64 / mb,
                total as f64 / mb
            )
            .map_err(|e| format!("Failed to write CSV row: {e}"))?;
        }

        Ok(records.len())
    }

    /// Persist a completed internet speed test result.
    pub fn insert_speed_test(&self, rec: &SpeedTestRecord) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO speed_tests (
                    timestamp, download_mbps, upload_mbps, ping_ms, jitter_ms,
                    packet_loss_pct, server_name, server_location, adapter_name, duration_secs
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    rec.timestamp,
                    rec.download_mbps,
                    rec.upload_mbps,
                    rec.ping_ms,
                    rec.jitter_ms,
                    rec.packet_loss_pct,
                    rec.server_name,
                    rec.server_location,
                    rec.adapter_name,
                    rec.duration_secs,
                ],
            )
            .map_err(|e| format!("Failed to insert speed test record: {e}"))?;
        Ok(())
    }

    /// Query most recent speed test results (newest first).
    pub fn query_speed_tests(&self, limit: usize) -> Vec<SpeedTestRecord> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, timestamp, download_mbps, upload_mbps, ping_ms, jitter_ms,
                    packet_loss_pct, server_name, server_location, adapter_name, duration_secs
             FROM speed_tests ORDER BY id DESC LIMIT ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
                Ok(SpeedTestRecord {
                    id: r.get(0)?,
                    timestamp: r.get(1)?,
                    download_mbps: r.get(2)?,
                    upload_mbps: r.get(3)?,
                    ping_ms: r.get(4)?,
                    jitter_ms: r.get(5)?,
                    packet_loss_pct: r.get(6)?,
                    server_name: r.get(7)?,
                    server_location: r.get(8)?,
                    adapter_name: r.get(9)?,
                    duration_secs: r.get(10)?,
                })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Delete all saved speed test history records.
    pub fn clear_speed_tests(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM speed_tests", [])
            .map_err(|e| format!("Failed to clear speed test history: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_usage_record_flush_and_query() {
        let mut db = UsageDatabase::open_in_memory().unwrap();
        db.record_deltas(&[
            AdapterDelta {
                adapter_id: "eth0".to_string(),
                adapter_name: "Ethernet".to_string(),
                upload_bytes: 1000,
                download_bytes: 5000,
            },
            AdapterDelta {
                adapter_id: "wifi0".to_string(),
                adapter_name: "Wi-Fi".to_string(),
                upload_bytes: 2000,
                download_bytes: 8000,
            },
        ]);
        db.flush().unwrap();

        let all = db.query_summary(None);
        assert_eq!(all.today.upload_bytes, 3000);
        assert_eq!(all.today.download_bytes, 13000);
        assert_eq!(all.today.total_bytes(), 16000);

        let eth = db.query_summary(Some("eth0"));
        assert_eq!(eth.today.upload_bytes, 1000);
        assert_eq!(eth.today.download_bytes, 5000);
    }

    #[test]
    fn test_speed_test_history_crud() {
        let db = UsageDatabase::open_in_memory().unwrap();
        let rec = SpeedTestRecord {
            id: 0,
            timestamp: "2026-12-27 21:00:00".to_string(),
            download_mbps: 142.5,
            upload_mbps: 38.2,
            ping_ms: 14.3,
            jitter_ms: 2.1,
            packet_loss_pct: None,
            server_name: "Cloudflare Edge".to_string(),
            server_location: "Frankfurt, DE".to_string(),
            adapter_name: "Wi-Fi".to_string(),
            duration_secs: 18.4,
        };
        db.insert_speed_test(&rec).unwrap();
        let rows = db.query_speed_tests(10);
        assert_eq!(rows.len(), 1);
        assert!((rows[0].download_mbps - 142.5).abs() < 0.01);
        assert_eq!(rows[0].server_name, "Cloudflare Edge");

        db.clear_speed_tests().unwrap();
        assert!(db.query_speed_tests(10).is_empty());
    }
}
