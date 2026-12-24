//! Native Linux desktop notifications and alarm sounds for ChronoCOSMIC.
//!
//! Periodically (every 30 seconds), the app calls `check_and_notify()`.
//! Using your saved preferences from SQLite, it checks for:
//! 1. Unnotified events within your chosen lead-time window (default 10 minutes).
//! 2. Unnotified, incomplete reminders whose due time has arrived.
//!
//! Pop-ups are sent over D-Bus via `notify-rust`, and optional alarm sounds
//! are played asynchronously using PipeWire (`pw-play`, falling back to `paplay`).

use crate::db::{AlarmSound, AppSettings, Database};
use chrono::{NaiveDateTime, NaiveTime, Timelike};
use notify_rust::{Hint, Notification, Timeout, Urgency};
use std::path::Path;
use std::process::{Command, Stdio};

/// Checks SQLite for upcoming events and due reminders, firing native notifications
/// and optional alarm sounds according to `settings`.
/// Returns the number of notifications successfully dispatched.
pub fn check_and_notify(
    db: &Database,
    now: NaiveDateTime,
    settings: &AppSettings,
) -> Result<usize, String> {
    let mut sent = 0;

    // 1. Upcoming events (using the user's configured lead time).
    if settings.notifications_enabled {
        for event in db.upcoming_unnotified_events(now, settings.event_lead_minutes)? {
            let start_dt = NaiveDateTime::new(event.date, event.start_time);
            let mins_away = (start_dt - now).num_minutes();

            let summary = if mins_away <= 0 {
                format!("Starting now: {}", event.title)
            } else {
                format!("In {mins_away} min: {}", event.title)
            };

            let mut body = format_time(event.start_time, settings.use_24h_time);
            if let Some(ref notes) = event.location_notes
                && !notes.trim().is_empty()
            {
                body.push_str(" • ");
                body.push_str(notes.trim());
            }

            if send_desktop_notification(&summary, &body, settings) {
                if settings.alarm_sound_enabled {
                    play_alarm_sound(settings.alarm_sound);
                }
                db.mark_event_notified(event.id)?;
                sent += 1;
            }
        }
    }

    // 2. Due reminders (still unchecked).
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
        .hint(Hint::SoundName(settings.alarm_sound.sound_name().to_string()));

    if settings.urgent_alarm {
        notification.urgency(Urgency::Critical).timeout(Timeout::Never);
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
        // Prefer PipeWire (`pw-play`) on modern Pop!_OS COSMIC, falling back to `paplay`.
        let played = Command::new("pw-play")
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        if !played {
            let _ = Command::new("paplay")
                .arg(path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });
}

/// Sends a single notification through the desktop's notification daemon.
/// Returns `true` if delivered, or logs and returns `false` if no daemon is available.
fn send_desktop_notification(summary: &str, body: &str, settings: &AppSettings) -> bool {
    let mut notification = Notification::new();
    notification
        .appname("ChronoCOSMIC")
        .icon("com.local.ChronoCOSMIC")
        .summary(summary)
        .body(body)
        .hint(Hint::SoundName(settings.alarm_sound.sound_name().to_string()));

    if settings.urgent_alarm {
        notification.urgency(Urgency::Critical).timeout(Timeout::Never);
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
