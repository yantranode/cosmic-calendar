//! Local SQLite storage and data models for ChronoCOSMIC.
//!
//! This module owns all calendar data types (`Event`, `Reminder`, `EventTag`)
//! and wraps `rusqlite` so the rest of the app never has to write raw SQL.
//! Everything is stored offline in `~/.local/share/chronocosmic/calendar.db`.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use directories::ProjectDirs;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Category tags that give each event a clear label and color dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventTag {
    Work,
    Personal,
    Health,
    Errand,
}

impl EventTag {
    /// Ordered list of all available tags (used by the editor selector).
    pub const ALL: [EventTag; 4] = [
        EventTag::Work,
        EventTag::Personal,
        EventTag::Health,
        EventTag::Errand,
    ];

    /// Human-readable label shown in the UI.
    pub fn label(self) -> &'static str {
        match self {
            EventTag::Work => "Work",
            EventTag::Personal => "Personal",
            EventTag::Health => "Health",
            EventTag::Errand => "Errand",
        }
    }

    /// Stable string stored in the SQLite `tag` column.
    pub fn as_str(self) -> &'static str {
        match self {
            EventTag::Work => "work",
            EventTag::Personal => "personal",
            EventTag::Health => "health",
            EventTag::Errand => "errand",
        }
    }

    /// Parses a tag string read back from SQLite, defaulting to `Personal`.
    pub fn from_db(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "work" => EventTag::Work,
            "health" => EventTag::Health,
            "errand" => EventTag::Errand,
            _ => EventTag::Personal,
        }
    }

    /// RGB color values (0.0..=1.0) balanced for both light and dark themes.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            EventTag::Work => [0.24, 0.53, 0.90],     // Cobalt blue
            EventTag::Personal => [0.90, 0.51, 0.25], // Warm coral-amber
            EventTag::Health => [0.20, 0.69, 0.48],   // Calm emerald
            EventTag::Errand => [0.60, 0.41, 0.86],   // Soft violet
        }
    }
}

impl std::fmt::Display for EventTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// A local calendar account (e.g. "Personal", "Work", or "alice@company.com").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarAccount {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub color_hex: String,
    pub visible: bool,
}

/// Fields needed to create or update a local calendar account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCalendarAccount {
    pub name: String,
    pub email: Option<String>,
    pub color_hex: String,
}

/// Preset color palette for calendar accounts.
pub const ACCOUNT_COLORS: [(&str, &str); 6] = [
    ("Blue", "#3D85E6"),
    ("Coral", "#E68540"),
    ("Emerald", "#33B37A"),
    ("Violet", "#9966DB"),
    ("Teal", "#1CA8A8"),
    ("Rose", "#DF5678"),
];

/// Parses a `#RRGGBB` hex color into normalized RGB floats (0.0..=1.0).
pub fn parse_hex_rgb(hex: &str) -> [f32; 3] {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        )
    {
        return [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0];
    }
    [0.24, 0.53, 0.90]
}

/// A scheduled calendar event saved in SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: i64,
    pub calendar_id: i64,
    pub title: String,
    pub date: NaiveDate,
    pub start_time: NaiveTime,
    pub end_time: Option<NaiveTime>,
    pub location_notes: Option<String>,
    pub tag: EventTag,
    pub notify_enabled: bool,
    /// True once the early lead-time heads-up has been sent (or skipped).
    pub notified: bool,
    /// True once the at-start alarm has been sent (or skipped for past events).
    pub start_notified: bool,
}

/// Fields needed to insert or update an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    pub calendar_id: i64,
    pub title: String,
    pub date: NaiveDate,
    pub start_time: NaiveTime,
    pub end_time: Option<NaiveTime>,
    pub location_notes: Option<String>,
    pub tag: EventTag,
    pub notify_enabled: bool,
}

/// A checkable reminder / task saved in SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub id: i64,
    pub calendar_id: i64,
    pub title: String,
    pub due_date: NaiveDate,
    pub due_time: Option<NaiveTime>,
    pub completed: bool,
    pub notify_enabled: bool,
    pub notified: bool,
}

/// Fields needed to insert or update a reminder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReminder {
    pub calendar_id: i64,
    pub title: String,
    pub due_date: NaiveDate,
    pub due_time: Option<NaiveTime>,
    pub notify_enabled: bool,
}

/// Sound preset played when an event notification or reminder alarm fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmSound {
    AlarmClock,
    Bell,
    Chime,
    Alert,
}

impl AlarmSound {
    pub const ALL: [AlarmSound; 4] = [
        AlarmSound::AlarmClock,
        AlarmSound::Bell,
        AlarmSound::Chime,
        AlarmSound::Alert,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AlarmSound::AlarmClock => "Alarm Clock",
            AlarmSound::Bell => "Bell",
            AlarmSound::Chime => "Chime",
            AlarmSound::Alert => "Alert",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AlarmSound::AlarmClock => "alarm_clock",
            AlarmSound::Bell => "bell",
            AlarmSound::Chime => "chime",
            AlarmSound::Alert => "alert",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "bell" => AlarmSound::Bell,
            "chime" => AlarmSound::Chime,
            "alert" => AlarmSound::Alert,
            _ => AlarmSound::AlarmClock,
        }
    }

    /// Standard Linux sound theme files (checked in order so it works across distros).
    pub fn candidate_paths(self) -> &'static [&'static str] {
        match self {
            AlarmSound::AlarmClock => &[
                "/usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga",
                "/usr/share/sounds/freedesktop/stereo/bell.oga",
            ],
            AlarmSound::Bell => &[
                "/usr/share/sounds/freedesktop/stereo/bell.oga",
                "/usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga",
            ],
            AlarmSound::Chime => &[
                "/usr/share/sounds/Pop/stereo/notification/complete.oga",
                "/usr/share/sounds/freedesktop/stereo/complete.oga",
            ],
            AlarmSound::Alert => &[
                "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
                "/usr/share/sounds/Pop/stereo/notification/message-new-instant.oga",
            ],
        }
    }

    /// Freedesktop sound name hint passed to the desktop notification daemon.
    pub fn sound_name(self) -> &'static str {
        match self {
            AlarmSound::AlarmClock => "alarm-clock-elapsed",
            AlarmSound::Bell => "bell",
            AlarmSound::Chime => "complete",
            AlarmSound::Alert => "dialog-information",
        }
    }
}

/// Lead-time presets (in minutes) shown in the Settings dropdown.
pub const LEAD_TIME_OPTIONS: [(i64, &str); 6] = [
    (0, "At start time"),
    (5, "5 minutes before"),
    (10, "10 minutes before"),
    (15, "15 minutes before"),
    (30, "30 minutes before"),
    (60, "1 hour before"),
];

/// Theme preference selectable inside Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const ALL: [ThemePreference; 3] = [
        ThemePreference::System,
        ThemePreference::Light,
        ThemePreference::Dark,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreference::System => "System",
            ThemePreference::Light => "Light",
            ThemePreference::Dark => "Dark",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "light" => ThemePreference::Light,
            "dark" => ThemePreference::Dark,
            _ => ThemePreference::System,
        }
    }
}

/// User preferences persisted locally in the SQLite `settings` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub notifications_enabled: bool,
    pub event_lead_minutes: i64,
    pub reminder_notifications: bool,
    pub alarm_sound_enabled: bool,
    pub alarm_sound: AlarmSound,
    pub urgent_alarm: bool,
    pub use_24h_time: bool,
    pub week_starts_monday: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            notifications_enabled: true,
            event_lead_minutes: 10,
            reminder_notifications: true,
            alarm_sound_enabled: true,
            alarm_sound: AlarmSound::AlarmClock,
            urgent_alarm: false,
            use_24h_time: false,
            week_starts_monday: false,
        }
    }
}

/// Compact indicator summary shown inside each day cell of the month grid.
#[derive(Debug, Clone, Default)]
pub struct DaySummary {
    /// Distinct event tags present on this day (in consistent order).
    pub event_tags: Vec<EventTag>,
    /// True if at least one reminder on this day is still incomplete.
    pub has_open_reminder: bool,
    /// True if the day has only completed reminders (and no open ones).
    pub has_done_reminder: bool,
}

/// Wraps the SQLite connection and provides high-level calendar queries.
pub struct Database {
    conn: Connection,
}

const DATE_FMT: &str = "%Y-%m-%d";
const TIME_FMT: &str = "%H:%M";

impl Database {
    /// Returns the standard Linux data path: `~/.local/share/chronocosmic/calendar.db`.
    pub fn default_db_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("com", "local", "chronocosmic") {
            return proj_dirs.data_local_dir().join("calendar.db");
        }

        // Fallback if XDG directories cannot be determined.
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".local/share/chronocosmic/calendar.db")
    }

    /// Opens (or creates) the default database file inside the user's data folder.
    pub fn open_default() -> Result<Self, String> {
        let path = Self::default_db_path();
        Self::open(&path)
    }

    /// Opens (or creates) a database at a specific file path and runs schema setup.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Could not create data directory {}: {e}",
                    parent.display()
                )
            })?;
        }

        let conn = Connection::open(path)
            .map_err(|e| format!("Could not open database {}: {e}", path.display()))?;

        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Creates an in-memory database (useful for tests or safe fallback).
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Creates tables, seeds a default local calendar account, and safely migrates older DBs.
    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA foreign_keys = ON;

                CREATE TABLE IF NOT EXISTS calendars (
                    id        INTEGER PRIMARY KEY AUTOINCREMENT,
                    name      TEXT NOT NULL,
                    email     TEXT,
                    color_hex TEXT NOT NULL DEFAULT '#3D85E6',
                    visible   INTEGER NOT NULL DEFAULT 1
                );

                CREATE TABLE IF NOT EXISTS events (
                    id             INTEGER PRIMARY KEY AUTOINCREMENT,
                    calendar_id    INTEGER NOT NULL DEFAULT 1,
                    title          TEXT NOT NULL,
                    date           TEXT NOT NULL,
                    start_time     TEXT NOT NULL,
                    end_time       TEXT,
                    location_notes TEXT,
                    tag            TEXT NOT NULL DEFAULT 'personal',
                    notify_enabled INTEGER NOT NULL DEFAULT 1,
                    notified       INTEGER NOT NULL DEFAULT 0,
                    start_notified INTEGER NOT NULL DEFAULT 0
                );

                CREATE INDEX IF NOT EXISTS idx_events_date ON events(date);

                CREATE TABLE IF NOT EXISTS reminders (
                    id             INTEGER PRIMARY KEY AUTOINCREMENT,
                    calendar_id    INTEGER NOT NULL DEFAULT 1,
                    title          TEXT NOT NULL,
                    due_date       TEXT NOT NULL,
                    due_time       TEXT,
                    completed      INTEGER NOT NULL DEFAULT 0,
                    notify_enabled INTEGER NOT NULL DEFAULT 1,
                    notified       INTEGER NOT NULL DEFAULT 0
                );

                CREATE INDEX IF NOT EXISTS idx_reminders_due_date ON reminders(due_date);

                CREATE TABLE IF NOT EXISTS settings (
                    key   TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                ",
            )
            .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

        // Ensure at least one default local calendar account exists.
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM calendars", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if count == 0 {
            self.conn
                .execute(
                    "INSERT INTO calendars (name, email, color_hex, visible)
                     VALUES (?1, ?2, ?3, 1)",
                    params!["My Calendar", "Local account", "#3D85E6"],
                )
                .map_err(|e| format!("Failed to seed default calendar: {e}"))?;
        }

        let default_cal_id: i64 = self
            .conn
            .query_row("SELECT id FROM calendars ORDER BY id ASC LIMIT 1", [], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?;

        // Safe migrations for existing databases created before calendar accounts existed.
        self.ensure_column(
            "events",
            "calendar_id",
            &format!("INTEGER NOT NULL DEFAULT {default_cal_id}"),
        )?;
        self.ensure_column(
            "reminders",
            "calendar_id",
            &format!("INTEGER NOT NULL DEFAULT {default_cal_id}"),
        )?;
        self.ensure_column("events", "notify_enabled", "INTEGER NOT NULL DEFAULT 1")?;
        self.ensure_column("events", "start_notified", "INTEGER NOT NULL DEFAULT 0")?;
        self.ensure_column("reminders", "notify_enabled", "INTEGER NOT NULL DEFAULT 1")?;

        Ok(())
    }

    /// Adds a column to an existing table if it isn't already present.
    fn ensure_column(&self, table: &str, column: &str, definition: &str) -> Result<(), String> {
        let mut stmt = self
            .conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| e.to_string())?;
        let exists = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .any(|name| name == column);

        if !exists {
            self.conn
                .execute(
                    &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
                    [],
                )
                .map_err(|e| format!("Failed to migrate {table}.{column}: {e}"))?;
        }
        Ok(())
    }

    /// Lists all local calendar accounts ordered by creation ID.
    pub fn calendars(&self) -> Result<Vec<CalendarAccount>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, email, color_hex, visible FROM calendars ORDER BY id ASC")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let visible: i64 = row.get(4)?;
                Ok(CalendarAccount {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    email: row.get(2)?,
                    color_hex: row.get(3)?,
                    visible: visible != 0,
                })
            })
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Adds a new local calendar account.
    pub fn add_calendar(&self, account: &NewCalendarAccount) -> Result<i64, String> {
        let name = account.name.trim();
        if name.is_empty() {
            return Err("Please enter a calendar name.".into());
        }
        let email = clean_optional_text(&account.email);
        self.conn
            .execute(
                "INSERT INTO calendars (name, email, color_hex, visible) VALUES (?1, ?2, ?3, 1)",
                params![name, email, account.color_hex.trim()],
            )
            .map_err(|e| format!("Failed to add calendar account: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Updates an existing calendar account's name, email label, and color.
    pub fn update_calendar(&self, id: i64, account: &NewCalendarAccount) -> Result<(), String> {
        let name = account.name.trim();
        if name.is_empty() {
            return Err("Please enter a calendar name.".into());
        }
        let email = clean_optional_text(&account.email);
        self.conn
            .execute(
                "UPDATE calendars SET name = ?1, email = ?2, color_hex = ?3 WHERE id = ?4",
                params![name, email, account.color_hex.trim(), id],
            )
            .map_err(|e| format!("Failed to update calendar account: {e}"))?;
        Ok(())
    }

    /// Shows or hides a calendar account's events and reminders in the calendar views.
    pub fn set_calendar_visible(&self, id: i64, visible: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE calendars SET visible = ?1 WHERE id = ?2",
                params![i64::from(visible), id],
            )
            .map_err(|e| format!("Failed to toggle calendar visibility: {e}"))?;
        Ok(())
    }

    /// Deletes a calendar account and reassigns its items to another account so nothing is lost.
    pub fn delete_calendar(&self, id: i64) -> Result<(), String> {
        let accounts = self.calendars()?;
        if accounts.len() <= 1 {
            return Err("You must keep at least one calendar account.".into());
        }
        let fallback_id = accounts
            .iter()
            .find(|c| c.id != id)
            .map(|c| c.id)
            .ok_or_else(|| "No fallback calendar found.".to_string())?;

        self.conn
            .execute(
                "UPDATE events SET calendar_id = ?1 WHERE calendar_id = ?2",
                params![fallback_id, id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "UPDATE reminders SET calendar_id = ?1 WHERE calendar_id = ?2",
                params![fallback_id, id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("DELETE FROM calendars WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete calendar account: {e}"))?;
        Ok(())
    }

    /// Lists visible events on `date`, sorted chronologically by start time.
    pub fn events_for_date(&self, date: NaiveDate) -> Result<Vec<Event>, String> {
        let date_str = date.format(DATE_FMT).to_string();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT e.id, e.calendar_id, e.title, e.date, e.start_time, e.end_time,
                        e.location_notes, e.tag, e.notify_enabled, e.notified, e.start_notified
                 FROM events e
                 LEFT JOIN calendars c ON c.id = e.calendar_id
                 WHERE e.date = ?1 AND IFNULL(c.visible, 1) = 1
                 ORDER BY e.start_time ASC, e.id ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![date_str], row_to_event)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Lists visible reminders on `date`. Open reminders appear first (timed before untimed),
    /// followed by completed reminders.
    pub fn reminders_for_date(&self, date: NaiveDate) -> Result<Vec<Reminder>, String> {
        let date_str = date.format(DATE_FMT).to_string();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.id, r.calendar_id, r.title, r.due_date, r.due_time,
                        r.completed, r.notify_enabled, r.notified
                 FROM reminders r
                 LEFT JOIN calendars c ON c.id = r.calendar_id
                 WHERE r.due_date = ?1 AND IFNULL(c.visible, 1) = 1
                 ORDER BY r.completed ASC,
                          CASE WHEN r.due_time IS NULL THEN 1 ELSE 0 END ASC,
                          r.due_time ASC,
                          r.id ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![date_str], row_to_reminder)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Searches all events across every date by title or location/notes.
    pub fn search_events(&self, query: &str) -> Result<Vec<Event>, String> {
        let pattern = format!("%{}%", query.trim());
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, date, start_time, end_time,
                        location_notes, tag, notify_enabled, notified, start_notified
                 FROM events
                 WHERE title LIKE ?1 COLLATE NOCASE
                    OR IFNULL(location_notes, '') LIKE ?1 COLLATE NOCASE
                 ORDER BY date ASC, start_time ASC
                 LIMIT 30",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![pattern], row_to_event)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Searches all reminders across every date by title.
    pub fn search_reminders(&self, query: &str) -> Result<Vec<Reminder>, String> {
        let pattern = format!("%{}%", query.trim());
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, due_date, due_time,
                        completed, notify_enabled, notified
                 FROM reminders
                 WHERE title LIKE ?1 COLLATE NOCASE
                 ORDER BY completed ASC, due_date ASC, due_time ASC
                 LIMIT 30",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![pattern], row_to_reminder)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Lists all events (used for `.ics` export).
    pub fn all_events(&self) -> Result<Vec<Event>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, date, start_time, end_time,
                        location_notes, tag, notify_enabled, notified, start_notified
                 FROM events
                 ORDER BY date ASC, start_time ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], row_to_event)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Lists all reminders (used for `.ics` export).
    pub fn all_reminders(&self) -> Result<Vec<Reminder>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, due_date, due_time,
                        completed, notify_enabled, notified
                 FROM reminders
                 ORDER BY due_date ASC, due_time ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], row_to_reminder)
            .map_err(|e| e.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }

    /// Builds dot indicator summaries for every day with visible items in the given date range.
    pub fn summaries_in_range(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<HashMap<NaiveDate, DaySummary>, String> {
        let start_str = start.format(DATE_FMT).to_string();
        let end_str = end.format(DATE_FMT).to_string();
        let mut summaries: HashMap<NaiveDate, DaySummary> = HashMap::new();

        // Collect unique event tags per day from visible calendars.
        let mut event_stmt = self
            .conn
            .prepare(
                "SELECT DISTINCT e.date, e.tag
                 FROM events e
                 LEFT JOIN calendars c ON c.id = e.calendar_id
                 WHERE e.date >= ?1 AND e.date <= ?2 AND IFNULL(c.visible, 1) = 1
                 ORDER BY e.date ASC",
            )
            .map_err(|e| e.to_string())?;

        let event_rows = event_stmt
            .query_map(params![start_str, end_str], |row| {
                let d: String = row.get(0)?;
                let t: String = row.get(1)?;
                Ok((d, t))
            })
            .map_err(|e| e.to_string())?;

        for row in event_rows {
            let (date_str, tag_str) = row.map_err(|e| e.to_string())?;
            if let Ok(date) = NaiveDate::parse_from_str(&date_str, DATE_FMT) {
                let tag = EventTag::from_db(&tag_str);
                let entry = summaries.entry(date).or_default();
                if !entry.event_tags.contains(&tag) {
                    entry.event_tags.push(tag);
                }
            }
        }

        // Keep tag dots in a predictable visual order.
        for summary in summaries.values_mut() {
            summary.event_tags.sort_by_key(|t| {
                EventTag::ALL
                    .iter()
                    .position(|all| all == t)
                    .unwrap_or(usize::MAX)
            });
        }

        // Collect reminder status per day from visible calendars.
        let mut rem_stmt = self
            .conn
            .prepare(
                "SELECT r.due_date, r.completed
                 FROM reminders r
                 LEFT JOIN calendars c ON c.id = r.calendar_id
                 WHERE r.due_date >= ?1 AND r.due_date <= ?2 AND IFNULL(c.visible, 1) = 1",
            )
            .map_err(|e| e.to_string())?;

        let rem_rows = rem_stmt
            .query_map(params![start_str, end_str], |row| {
                let d: String = row.get(0)?;
                let done: i64 = row.get(1)?;
                Ok((d, done != 0))
            })
            .map_err(|e| e.to_string())?;

        for row in rem_rows {
            let (date_str, completed) = row.map_err(|e| e.to_string())?;
            if let Ok(date) = NaiveDate::parse_from_str(&date_str, DATE_FMT) {
                let entry = summaries.entry(date).or_default();
                if completed {
                    entry.has_done_reminder = true;
                } else {
                    entry.has_open_reminder = true;
                }
            }
        }

        Ok(summaries)
    }

    /// Inserts a new event and initializes its two-stage alert flags cleanly.
    ///
    /// If the user creates an event that is *already* inside the early lead window
    /// (for example, 3 minutes from now with a 10-minute lead time), we skip the
    /// immediate early heads-up so it doesn't spam right on Save—and still fire the
    /// crisp at-start alarm right when the scheduled time arrives!
    pub fn add_event(
        &self,
        event: &NewEvent,
        now: NaiveDateTime,
        lead_minutes: i64,
    ) -> Result<i64, String> {
        let end_time = event.end_time.map(|t| t.format(TIME_FMT).to_string());
        let notes = clean_optional_text(&event.location_notes);
        let (lead_notified, start_notified) =
            initial_event_alert_flags(event.date, event.start_time, now, lead_minutes);

        self.conn
            .execute(
                "INSERT INTO events (
                    calendar_id, title, date, start_time, end_time,
                    location_notes, tag, notify_enabled, notified, start_notified
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    event.calendar_id,
                    event.title.trim(),
                    event.date.format(DATE_FMT).to_string(),
                    event.start_time.format(TIME_FMT).to_string(),
                    end_time,
                    notes,
                    event.tag.as_str(),
                    i64::from(event.notify_enabled),
                    i64::from(lead_notified),
                    i64::from(start_notified),
                ],
            )
            .map_err(|e| format!("Failed to add event: {e}"))?;

        Ok(self.conn.last_insert_rowid())
    }

    /// Updates an existing event. Recomputes alert flags if its date or start time changed.
    pub fn update_event(
        &self,
        id: i64,
        event: &NewEvent,
        now: NaiveDateTime,
        lead_minutes: i64,
    ) -> Result<(), String> {
        let date_str = event.date.format(DATE_FMT).to_string();
        let start_str = event.start_time.format(TIME_FMT).to_string();
        let end_time = event.end_time.map(|t| t.format(TIME_FMT).to_string());
        let notes = clean_optional_text(&event.location_notes);
        let (new_lead, new_start) =
            initial_event_alert_flags(event.date, event.start_time, now, lead_minutes);

        self.conn
            .execute(
                "UPDATE events
                 SET notified = CASE
                        WHEN date != ?3 OR start_time != ?4 THEN ?9
                        ELSE notified
                     END,
                     start_notified = CASE
                        WHEN date != ?3 OR start_time != ?4 THEN ?10
                        ELSE start_notified
                     END,
                     calendar_id = ?1,
                     title = ?2,
                     date = ?3,
                     start_time = ?4,
                     end_time = ?5,
                     location_notes = ?6,
                     tag = ?7,
                     notify_enabled = ?8
                 WHERE id = ?11",
                params![
                    event.calendar_id,
                    event.title.trim(),
                    date_str,
                    start_str,
                    end_time,
                    notes,
                    event.tag.as_str(),
                    i64::from(event.notify_enabled),
                    i64::from(new_lead),
                    i64::from(new_start),
                    id,
                ],
            )
            .map_err(|e| format!("Failed to update event: {e}"))?;

        Ok(())
    }

    /// Deletes an event by ID.
    pub fn delete_event(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM events WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete event: {e}"))?;
        Ok(())
    }

    /// Inserts a new reminder and returns its generated row ID.
    pub fn add_reminder(&self, reminder: &NewReminder) -> Result<i64, String> {
        let due_time = reminder.due_time.map(|t| t.format(TIME_FMT).to_string());
        self.conn
            .execute(
                "INSERT INTO reminders (
                    calendar_id, title, due_date, due_time, completed, notify_enabled, notified
                 )
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, 0)",
                params![
                    reminder.calendar_id,
                    reminder.title.trim(),
                    reminder.due_date.format(DATE_FMT).to_string(),
                    due_time,
                    i64::from(reminder.notify_enabled),
                ],
            )
            .map_err(|e| format!("Failed to add reminder: {e}"))?;

        Ok(self.conn.last_insert_rowid())
    }

    /// Updates an existing reminder. Resets `notified` if its date or time changed.
    pub fn update_reminder(&self, id: i64, reminder: &NewReminder) -> Result<(), String> {
        let date_str = reminder.due_date.format(DATE_FMT).to_string();
        let time_str = reminder.due_time.map(|t| t.format(TIME_FMT).to_string());

        self.conn
            .execute(
                "UPDATE reminders
                 SET notified = CASE
                        WHEN due_date != ?3 OR IFNULL(due_time, '') != IFNULL(?4, '') THEN 0
                        ELSE notified
                     END,
                     calendar_id = ?1,
                     title = ?2,
                     due_date = ?3,
                     due_time = ?4,
                     notify_enabled = ?5
                 WHERE id = ?6",
                params![
                    reminder.calendar_id,
                    reminder.title.trim(),
                    date_str,
                    time_str,
                    i64::from(reminder.notify_enabled),
                    id,
                ],
            )
            .map_err(|e| format!("Failed to update reminder: {e}"))?;

        Ok(())
    }

    /// Marks a reminder complete or incomplete.
    pub fn set_reminder_completed(&self, id: i64, completed: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE reminders SET completed = ?1 WHERE id = ?2",
                params![i64::from(completed), id],
            )
            .map_err(|e| format!("Failed to update reminder state: {e}"))?;
        Ok(())
    }

    /// Deletes a reminder by ID.
    pub fn delete_reminder(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM reminders WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete reminder: {e}"))?;
        Ok(())
    }

    /// Loads user settings from SQLite, falling back to sensible defaults for missing keys.
    pub fn load_settings(&self) -> Result<AppSettings, String> {
        let mut settings = AppSettings::default();
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let k: String = row.get(0)?;
                let v: String = row.get(1)?;
                Ok((k, v))
            })
            .map_err(|e| e.to_string())?;

        for row in rows {
            let (key, value) = row.map_err(|e| e.to_string())?;
            match key.as_str() {
                "theme" => settings.theme = ThemePreference::from_db(&value),
                "notifications_enabled" => settings.notifications_enabled = value == "1",
                "event_lead_minutes" => {
                    if let Ok(mins) = value.parse::<i64>() {
                        settings.event_lead_minutes = mins.max(0);
                    }
                }
                "reminder_notifications" => settings.reminder_notifications = value == "1",
                "alarm_sound_enabled" => settings.alarm_sound_enabled = value == "1",
                "alarm_sound" => settings.alarm_sound = AlarmSound::from_db(&value),
                "urgent_alarm" => settings.urgent_alarm = value == "1",
                "use_24h_time" => settings.use_24h_time = value == "1",
                "week_starts_monday" => settings.week_starts_monday = value == "1",
                _ => {}
            }
        }

        Ok(settings)
    }

    /// Saves all user settings atomically into the SQLite `settings` table.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let pairs: [(&str, String); 9] = [
            ("theme", settings.theme.as_str().into()),
            (
                "notifications_enabled",
                bool_str(settings.notifications_enabled).into(),
            ),
            ("event_lead_minutes", settings.event_lead_minutes.to_string()),
            (
                "reminder_notifications",
                bool_str(settings.reminder_notifications).into(),
            ),
            (
                "alarm_sound_enabled",
                bool_str(settings.alarm_sound_enabled).into(),
            ),
            ("alarm_sound", settings.alarm_sound.as_str().into()),
            ("urgent_alarm", bool_str(settings.urgent_alarm).into()),
            ("use_24h_time", bool_str(settings.use_24h_time).into()),
            (
                "week_starts_monday",
                bool_str(settings.week_starts_monday).into(),
            ),
        ];

        for (key, value) in pairs {
            self.conn
                .execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )
                .map_err(|e| format!("Failed to save setting {key}: {e}"))?;
        }
        Ok(())
    }

    /// Finds events ready for their early lead-time heads-up notification.
    /// Only matches events that are still strictly in the future (`event_dt > now`).
    pub fn lead_unnotified_events(
        &self,
        now: NaiveDateTime,
        lead_minutes: i64,
    ) -> Result<Vec<Event>, String> {
        if lead_minutes <= 0 {
            return Ok(Vec::new());
        }
        let window_end = now + chrono::Duration::minutes(lead_minutes);
        let start_date = now.date().format(DATE_FMT).to_string();
        let end_date = window_end.date().format(DATE_FMT).to_string();

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, date, start_time, end_time,
                        location_notes, tag, notify_enabled, notified, start_notified
                 FROM events
                 WHERE notify_enabled = 1
                   AND notified = 0
                   AND start_notified = 0
                   AND date >= ?1 AND date <= ?2
                 ORDER BY date ASC, start_time ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![start_date, end_date], row_to_event)
            .map_err(|e| e.to_string())?;

        let mut due = Vec::new();
        for row in rows {
            let event = row.map_err(|e| e.to_string())?;
            let event_dt = NaiveDateTime::new(event.date, event.start_time);
            if event_dt > now && event_dt <= window_end {
                due.push(event);
            }
        }
        Ok(due)
    }

    /// Finds events whose scheduled start time has arrived (with a 15-minute catch-up window).
    pub fn start_unnotified_events(&self, now: NaiveDateTime) -> Result<Vec<Event>, String> {
        let lookback = now - chrono::Duration::minutes(15);
        let start_date = lookback.date().format(DATE_FMT).to_string();
        let end_date = now.date().format(DATE_FMT).to_string();

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, date, start_time, end_time,
                        location_notes, tag, notify_enabled, notified, start_notified
                 FROM events
                 WHERE notify_enabled = 1
                   AND start_notified = 0
                   AND date >= ?1 AND date <= ?2
                 ORDER BY date ASC, start_time ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![start_date, end_date], row_to_event)
            .map_err(|e| e.to_string())?;

        let mut due = Vec::new();
        for row in rows {
            let event = row.map_err(|e| e.to_string())?;
            let event_dt = NaiveDateTime::new(event.date, event.start_time);
            if event_dt >= lookback && event_dt <= now {
                due.push(event);
            }
        }
        Ok(due)
    }

    /// Finds incomplete, unnotified reminders whose due time has arrived recently
    /// (within the last 60 minutes, to avoid flooding stale notifications on launch).
    pub fn due_unnotified_reminders(&self, now: NaiveDateTime) -> Result<Vec<Reminder>, String> {
        let lookback = now - chrono::Duration::minutes(60);
        let start_date = lookback.date().format(DATE_FMT).to_string();
        let end_date = now.date().format(DATE_FMT).to_string();

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, calendar_id, title, due_date, due_time,
                        completed, notify_enabled, notified
                 FROM reminders
                 WHERE completed = 0
                   AND notify_enabled = 1
                   AND notified = 0
                   AND due_time IS NOT NULL
                   AND due_date >= ?1
                   AND due_date <= ?2
                 ORDER BY due_date ASC, due_time ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![start_date, end_date], row_to_reminder)
            .map_err(|e| e.to_string())?;

        let mut due = Vec::new();
        for row in rows {
            let reminder = row.map_err(|e| e.to_string())?;
            if let Some(time) = reminder.due_time {
                let due_dt = NaiveDateTime::new(reminder.due_date, time);
                if due_dt >= lookback && due_dt <= now {
                    due.push(reminder);
                }
            }
        }
        Ok(due)
    }

    /// Marks an event's early heads-up notification as sent.
    pub fn mark_event_notified(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("UPDATE events SET notified = 1 WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Marks an event's at-start alarm as sent (and also closes the early heads-up stage).
    pub fn mark_event_start_notified(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE events SET notified = 1, start_notified = 1 WHERE id = ?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Marks a reminder so its desktop notification is only sent once.
    pub fn mark_reminder_notified(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE reminders SET notified = 1 WHERE id = ?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Computes `(lead_notified, start_notified)` when creating or rescheduling an event.
fn initial_event_alert_flags(
    date: NaiveDate,
    start_time: NaiveTime,
    now: NaiveDateTime,
    lead_minutes: i64,
) -> (bool, bool) {
    let event_dt = NaiveDateTime::new(date, start_time);
    if event_dt <= now {
        // Event is already in the past; never fire a bogus alarm right after saving.
        return (true, true);
    }
    if lead_minutes <= 0 {
        return (true, false);
    }
    let lead_trigger_at = event_dt - chrono::Duration::minutes(lead_minutes);
    // If created already inside the lead window, skip the instant heads-up
    // and still fire the scheduled at-start alarm on time.
    let lead_already_passed = lead_trigger_at <= now;
    (lead_already_passed, false)
}

fn bool_str(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn clean_optional_text(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let date_str: String = row.get(3)?;
    let start_str: String = row.get(4)?;
    let end_str: Option<String> = row.get(5)?;
    let tag_str: String = row.get(7)?;
    let notify_enabled: i64 = row.get(8)?;
    let notified: i64 = row.get(9)?;
    let start_notified: i64 = row.get(10)?;

    let date = NaiveDate::parse_from_str(&date_str, DATE_FMT)
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let start_time = NaiveTime::parse_from_str(&start_str, TIME_FMT)
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    let end_time = end_str.and_then(|s| NaiveTime::parse_from_str(&s, TIME_FMT).ok());

    Ok(Event {
        id: row.get(0)?,
        calendar_id: row.get(1)?,
        title: row.get(2)?,
        date,
        start_time,
        end_time,
        location_notes: row.get(6)?,
        tag: EventTag::from_db(&tag_str),
        notify_enabled: notify_enabled != 0,
        notified: notified != 0,
        start_notified: start_notified != 0,
    })
}

fn row_to_reminder(row: &rusqlite::Row<'_>) -> rusqlite::Result<Reminder> {
    let date_str: String = row.get(3)?;
    let time_str: Option<String> = row.get(4)?;
    let completed: i64 = row.get(5)?;
    let notify_enabled: i64 = row.get(6)?;
    let notified: i64 = row.get(7)?;

    let due_date = NaiveDate::parse_from_str(&date_str, DATE_FMT)
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let due_time = time_str.and_then(|s| NaiveTime::parse_from_str(&s, TIME_FMT).ok());

    Ok(Reminder {
        id: row.get(0)?,
        calendar_id: row.get(1)?,
        title: row.get(2)?,
        due_date,
        due_time,
        completed: completed != 0,
        notify_enabled: notify_enabled != 0,
        notified: notified != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDateTime::new(
            NaiveDate::from_ymd_opt(y, m, d).unwrap(),
            NaiveTime::from_hms_opt(h, min, 0).unwrap(),
        )
    }

    #[test]
    fn event_crud_and_chronological_sort() {
        let db = Database::open_in_memory().unwrap();
        let cal_id = db.calendars().unwrap()[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        let now = dt(2026, 12, 24, 8, 0);

        let id_late = db
            .add_event(
                &NewEvent {
                    calendar_id: cal_id,
                    title: "Dinner".into(),
                    date,
                    start_time: NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
                    end_time: None,
                    location_notes: Some("Home".into()),
                    tag: EventTag::Personal,
                    notify_enabled: true,
                },
                now,
                10,
            )
            .unwrap();

        let id_early = db
            .add_event(
                &NewEvent {
                    calendar_id: cal_id,
                    title: "Standup".into(),
                    date,
                    start_time: NaiveTime::from_hms_opt(9, 30, 0).unwrap(),
                    end_time: Some(NaiveTime::from_hms_opt(10, 0, 0).unwrap()),
                    location_notes: None,
                    tag: EventTag::Work,
                    notify_enabled: true,
                },
                now,
                10,
            )
            .unwrap();

        let events = db.events_for_date(date).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].id, id_early);
        assert_eq!(events[1].id, id_late);

        db.update_event(
            id_early,
            &NewEvent {
                calendar_id: cal_id,
                title: "Team Sync".into(),
                date,
                start_time: NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
                end_time: Some(NaiveTime::from_hms_opt(10, 30, 0).unwrap()),
                location_notes: Some("Room B".into()),
                tag: EventTag::Work,
                notify_enabled: true,
            },
            now,
            10,
        )
        .unwrap();

        let updated = db.events_for_date(date).unwrap();
        assert_eq!(updated[0].title, "Team Sync");
        assert_eq!(updated[0].location_notes.as_deref(), Some("Room B"));

        // Verify cross-date search.
        assert_eq!(db.search_events("room b").unwrap().len(), 1);
        assert_eq!(db.search_events("dinner").unwrap().len(), 1);

        db.delete_event(id_late).unwrap();
        assert_eq!(db.events_for_date(date).unwrap().len(), 1);
    }

    #[test]
    fn two_stage_event_alerts_and_no_immediate_spam() {
        let db = Database::open_in_memory().unwrap();
        let cal_id = db.calendars().unwrap()[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();

        // Case 1: Event created 20 minutes ahead with 10-minute lead time.
        let created_at = dt(2026, 12, 24, 14, 0);
        let far_id = db
            .add_event(
                &NewEvent {
                    calendar_id: cal_id,
                    title: "Design Review".into(),
                    date,
                    start_time: NaiveTime::from_hms_opt(14, 20, 0).unwrap(),
                    end_time: None,
                    location_notes: None,
                    tag: EventTag::Work,
                    notify_enabled: true,
                },
                created_at,
                10,
            )
            .unwrap();

        assert!(db.lead_unnotified_events(created_at, 10).unwrap().is_empty());
        assert!(db.start_unnotified_events(created_at).unwrap().is_empty());

        // At T-10 min -> early heads-up fires once.
        let at_lead = dt(2026, 12, 24, 14, 10);
        assert_eq!(db.lead_unnotified_events(at_lead, 10).unwrap().len(), 1);
        assert!(db.start_unnotified_events(at_lead).unwrap().is_empty());
        db.mark_event_notified(far_id).unwrap();
        assert!(db.lead_unnotified_events(at_lead, 10).unwrap().is_empty());

        // At T=0 -> at-start alarm fires once.
        let at_start = dt(2026, 12, 24, 14, 20);
        assert_eq!(db.start_unnotified_events(at_start).unwrap().len(), 1);
        db.mark_event_start_notified(far_id).unwrap();
        assert!(db.start_unnotified_events(at_start).unwrap().is_empty());

        // Case 2: Event created only 3 minutes ahead (already inside 10-min lead window).
        // Must NOT spam immediately on save, and MUST still alarm at scheduled start time!
        let soon_now = dt(2026, 12, 24, 15, 0);
        db.add_event(
            &NewEvent {
                calendar_id: cal_id,
                title: "Quick Call".into(),
                date,
                start_time: NaiveTime::from_hms_opt(15, 3, 0).unwrap(),
                end_time: None,
                location_notes: None,
                tag: EventTag::Personal,
                notify_enabled: true,
            },
            soon_now,
            10,
        )
        .unwrap();

        assert!(db.lead_unnotified_events(soon_now, 10).unwrap().is_empty());
        assert!(db.start_unnotified_events(soon_now).unwrap().is_empty());
        assert_eq!(
            db.start_unnotified_events(dt(2026, 12, 24, 15, 3))
                .unwrap()
                .len(),
            1
        );

        // Case 3: Muted event never fires.
        db.add_event(
            &NewEvent {
                calendar_id: cal_id,
                title: "Silent Block".into(),
                date,
                start_time: NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
                end_time: None,
                location_notes: None,
                tag: EventTag::Personal,
                notify_enabled: false,
            },
            soon_now,
            10,
        )
        .unwrap();
        assert!(
            db.start_unnotified_events(dt(2026, 12, 24, 16, 0))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn reminder_crud_and_notification_windows() {
        let db = Database::open_in_memory().unwrap();
        let cal_id = db.calendars().unwrap()[0].id;
        let date = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();

        let rem_id = db
            .add_reminder(&NewReminder {
                calendar_id: cal_id,
                title: "Take vitamins".into(),
                due_date: date,
                due_time: Some(NaiveTime::from_hms_opt(14, 0, 0).unwrap()),
                notify_enabled: true,
            })
            .unwrap();

        let now = dt(2026, 12, 24, 14, 0);
        assert_eq!(db.due_unnotified_reminders(now).unwrap().len(), 1);
        db.mark_reminder_notified(rem_id).unwrap();
        assert!(db.due_unnotified_reminders(now).unwrap().is_empty());

        db.set_reminder_completed(rem_id, true).unwrap();
        let reminders = db.reminders_for_date(date).unwrap();
        assert!(reminders[0].completed);
        assert_eq!(db.search_reminders("vitamins").unwrap().len(), 1);
    }

    #[test]
    fn settings_roundtrip_and_zero_lead_window() {
        let db = Database::open_in_memory().unwrap();
        let cal_id = db.calendars().unwrap()[0].id;
        assert_eq!(db.load_settings().unwrap(), AppSettings::default());

        let custom = AppSettings {
            theme: ThemePreference::Light,
            notifications_enabled: true,
            event_lead_minutes: 0,
            reminder_notifications: false,
            alarm_sound_enabled: true,
            alarm_sound: AlarmSound::Bell,
            urgent_alarm: true,
            use_24h_time: true,
            week_starts_monday: true,
        };
        db.save_settings(&custom).unwrap();
        assert_eq!(db.load_settings().unwrap(), custom);

        let date = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        db.add_event(
            &NewEvent {
                calendar_id: cal_id,
                title: "Standup".into(),
                date,
                start_time: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                end_time: None,
                location_notes: None,
                tag: EventTag::Work,
                notify_enabled: true,
            },
            dt(2026, 12, 24, 8, 55),
            0,
        )
        .unwrap();

        // Catch-up window still catches an event even a minute after start.
        assert_eq!(
            db.start_unnotified_events(dt(2026, 12, 24, 9, 1))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn calendar_accounts_filter_and_reassign_on_delete() {
        let db = Database::open_in_memory().unwrap();
        let default_id = db.calendars().unwrap()[0].id;

        assert!(db.delete_calendar(default_id).is_err());

        let work_id = db
            .add_calendar(&NewCalendarAccount {
                name: "Work".into(),
                email: Some("me@work.org".into()),
                color_hex: "#E68540".into(),
            })
            .unwrap();

        let date = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        db.add_event(
            &NewEvent {
                calendar_id: work_id,
                title: "Sprint Planning".into(),
                date,
                start_time: NaiveTime::from_hms_opt(11, 0, 0).unwrap(),
                end_time: None,
                location_notes: None,
                tag: EventTag::Work,
                notify_enabled: true,
            },
            dt(2026, 12, 24, 9, 0),
            10,
        )
        .unwrap();

        assert_eq!(db.events_for_date(date).unwrap().len(), 1);
        db.set_calendar_visible(work_id, false).unwrap();
        assert!(db.events_for_date(date).unwrap().is_empty());

        db.delete_calendar(work_id).unwrap();
        let remaining = db.events_for_date(date).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].calendar_id, default_id);
    }
}
