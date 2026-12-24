//! Native Linux desktop notifications, alarm sounds, and `.ics` export for ChronoCOSMIC.
//!
//! Every 5 seconds, the app calls `check_and_notify()`. Using your saved preferences
//! from SQLite, it runs a two-stage event alert flow:
//! 1. **Early heads-up** at your configured lead time (e.g. 10 minutes before start).
//! 2. **At-start alarm** right when the scheduled event start time arrives.
//!
//! Events created already inside the lead window skip the immediate heads-up so they
//! never spam right after saving—and still fire the scheduled alarm at start time!
//! Timed reminders also notify right when due.

use crate::db::{AlarmSound, AppSettings, Database};
use chrono::{Duration, Local, NaiveDateTime, NaiveTime, Timelike};
use notify_rust::{Hint, Notification, Timeout, Urgency};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Checks SQLite for upcoming events (two-stage) and due reminders.
/// Returns the number of notifications successfully dispatched.
pub fn check_and_notify(
    db: &Database,
    now: NaiveDateTime,
    settings: &AppSettings,
) -> Result<usize, String> {
    let mut sent = 0;

    if settings.notifications_enabled {
        // Stage 1: Early lead-time heads-up (only for events still in the future).
        for event in db.lead_unnotified_events(now, settings.event_lead_minutes)? {
            let start_dt = NaiveDateTime::new(event.date, event.start_time);
            let mins_away = ((start_dt - now).num_seconds() + 59) / 60;
            let summary = format!("In {mins_away} min: {}", event.title);
            let body = format_event_body(
                event.start_time,
                event.location_notes.as_deref(),
                settings.use_24h_time,
            );

            if send_desktop_notification(&summary, &body, settings) {
                if settings.alarm_sound_enabled {
                    play_alarm_sound(settings.alarm_sound);
                }
                db.mark_event_notified(event.id)?;
                sent += 1;
            }
        }

        // Stage 2: Crisp on-time alarm when the event actually starts.
        for event in db.start_unnotified_events(now)? {
            let summary = format!("Starting now: {}", event.title);
            let body = format_event_body(
                event.start_time,
                event.location_notes.as_deref(),
                settings.use_24h_time,
            );

            if send_desktop_notification(&summary, &body, settings) {
                if settings.alarm_sound_enabled {
                    play_alarm_sound(settings.alarm_sound);
                }
                db.mark_event_start_notified(event.id)?;
                sent += 1;
            }
        }
    }

    // Stage 3: Due reminders (still unchecked, notifications enabled).
    if settings.reminder_notifications {
        for reminder in db.due_unnotified_reminders(now)? {
            let summary = format!("Reminder: {}", reminder.title);
            let body = match reminder.due_time {
                Some(time) => format!("Due at {}", format_time(time, settings.use_24h_time)),
                None => "Due today".to_string(),
            };

            if send_desktop_notification(&summary, &body, settings) {
                if settings.alarm_sound_enabled {
                    play_alarm_sound(settings.alarm_sound);
                }
                db.mark_reminder_notified(reminder.id)?;
                sent += 1;
            }
        }
    }

    Ok(sent)
}

/// Sends an immediate test notification (and alarm sound if enabled) from Settings.
pub fn send_test_notification(settings: &AppSettings) -> Result<(), String> {
    let summary = "ChronoCOSMIC Test Alarm";
    let body = if settings.alarm_sound_enabled {
        format!(
            "Desktop notifications and {} sound are working!",
            settings.alarm_sound.label()
        )
    } else {
        "Desktop notifications are working! (Alarm sound is muted.)".to_string()
    };

    let mut notification = Notification::new();
    notification
        .appname("ChronoCOSMIC")
        .icon("com.local.ChronoCOSMIC")
        .summary(summary)
        .body(&body)
        .hint(Hint::SoundName(
            settings.alarm_sound.sound_name().to_string(),
        ));

    if settings.urgent_alarm {
        notification
            .urgency(Urgency::Critical)
            .timeout(Timeout::Never);
    } else {
        notification.timeout(Timeout::Milliseconds(8000));
    }

    notification
        .show()
        .map_err(|err| format!("Could not send notification: {err}"))?;

    if settings.alarm_sound_enabled {
        play_alarm_sound(settings.alarm_sound);
    }

    Ok(())
}

/// Exports all events and reminders to a standard RFC 5545 `.ics` file.
pub fn export_ics(db: &Database) -> Result<PathBuf, String> {
    let events = db.all_events()?;
    let reminders = db.all_reminders()?;
    let today = Local::now().date_naive();

    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//ChronoCOSMIC//EN\r\nCALSCALE:GREGORIAN\r\n",
    );

    let stamp = Local::now().format("%Y%m%dT%H%M%S").to_string();

    for event in events {
        let start_dt = NaiveDateTime::new(event.date, event.start_time);
        let end_dt = match event.end_time {
            Some(end) => NaiveDateTime::new(event.date, end),
            None => start_dt + Duration::hours(1),
        };
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:event-{}@chronocosmic.local\r\n", event.id));
        out.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        out.push_str(&format!("DTSTART:{}\r\n", start_dt.format("%Y%m%dT%H%M%S")));
        out.push_str(&format!("DTEND:{}\r\n", end_dt.format("%Y%m%dT%H%M%S")));
        out.push_str(&format!("SUMMARY:{}\r\n", escape_ics(&event.title)));
        out.push_str(&format!("CATEGORIES:{}\r\n", event.tag.label()));
        if let Some(ref notes) = event.location_notes
            && !notes.trim().is_empty()
        {
            out.push_str(&format!("DESCRIPTION:{}\r\n", escape_ics(notes.trim())));
        }
        out.push_str("END:VEVENT\r\n");
    }

    for rem in reminders {
        out.push_str("BEGIN:VTODO\r\n");
        out.push_str(&format!("UID:reminder-{}@chronocosmic.local\r\n", rem.id));
        out.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        if let Some(time) = rem.due_time {
            let due_dt = NaiveDateTime::new(rem.due_date, time);
            out.push_str(&format!("DUE:{}\r\n", due_dt.format("%Y%m%dT%H%M%S")));
        } else {
            out.push_str(&format!(
                "DUE;VALUE=DATE:{}\r\n",
                rem.due_date.format("%Y%m%d")
            ));
        }
        out.push_str(&format!("SUMMARY:{}\r\n", escape_ics(&rem.title)));
        out.push_str(&format!(
            "STATUS:{}\r\n",
            if rem.completed {
                "COMPLETED"
            } else {
                "NEEDS-ACTION"
            }
        ));
        out.push_str("END:VTODO\r\n");
    }

    out.push_str("END:VCALENDAR\r\n");

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let docs_dir = home.join("Documents");
    let target_dir = if docs_dir.is_dir() { docs_dir } else { home };
    let path = target_dir.join(format!(
        "chronocosmic-backup-{}.ics",
        today.format("%Y-%m-%d")
    ));

    fs::write(&path, out).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(path)
}

/// Plays the chosen alarm sound file on a background thread without blocking the UI.
pub fn play_alarm_sound(sound: AlarmSound) {
    let Some(path) = sound
        .candidate_paths()
        .iter()
        .copied()
        .find(|p| Path::new(p).exists())
    else {
        return;
    };

    std::thread::spawn(move || {
        // Prefer PipeWire (`pw-play`) on Pop!_OS COSMIC, falling back to `paplay` / `aplay`.
        for player in ["pw-play", "paplay", "aplay"] {
            let ok = Command::new(player)
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                break;
            }
        }
    });
}

fn format_event_body(start_time: NaiveTime, notes: Option<&str>, use_24h: bool) -> String {
    let mut body = format_time(start_time, use_24h);
    if let Some(text) = notes
        && !text.trim().is_empty()
    {
        body.push_str(" • ");
        body.push_str(text.trim());
    }
    body
}

fn escape_ics(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Sends a single notification through the desktop's notification daemon.
fn send_desktop_notification(summary: &str, body: &str, settings: &AppSettings) -> bool {
    let mut notification = Notification::new();
    notification
        .appname("ChronoCOSMIC")
        .icon("com.local.ChronoCOSMIC")
        .summary(summary)
        .body(body)
        .hint(Hint::SoundName(
            settings.alarm_sound.sound_name().to_string(),
        ));

    if settings.urgent_alarm {
        notification
            .urgency(Urgency::Critical)
            .timeout(Timeout::Never);
    } else {
        notification.timeout(Timeout::Milliseconds(8000));
    }

    match notification.show() {
        Ok(_) => true,
        Err(err) => {
            eprintln!("ChronoCOSMIC notification error: {err}");
            false
        }
    }
}

/// Formats a time according to the user's 12-hour / 24-hour display preference.
pub fn format_time(time: NaiveTime, use_24h: bool) -> String {
    if use_24h {
        return format!("{:02}:{:02}", time.hour(), time.minute());
    }

    let hour24 = time.hour();
    let minute = time.minute();
    let (hour12, suffix) = match hour24 {
        0 => (12, "AM"),
        1..=11 => (hour24, "AM"),
        12 => (12, "PM"),
        _ => (hour24 - 12, "PM"),
    };
    format!("{hour12}:{minute:02} {suffix}")
}
