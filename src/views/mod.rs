//! UI view modules for ChronoCOSMIC.
//!
//! - `month`: The left-pane Month View calendar grid and navigation controls.
//! - `agenda`: The right-pane Selected Day Agenda with events and checkable reminders.
//! - `detail`: Read-only Event Detail modal when clicking a saved event.
//! - `editor`: The modal create/edit dialog for both events and reminders.
//! - `settings`: The modal Settings dialog for theme, accounts, notifications, and alarms.

pub mod agenda;
pub mod detail;
pub mod editor;
pub mod month;
pub mod settings;

use crate::db::{EventTag, parse_hex_rgb};
use cosmic::iced::Color;

/// Converts an `EventTag`'s plain RGB array into an `iced::Color`.
pub fn tag_color(tag: EventTag) -> Color {
    let [r, g, b] = tag.rgb();
    Color::from_rgb(r, g, b)
}

/// Converts a calendar account's `#RRGGBB` hex string into an `iced::Color`.
pub fn hex_color(hex: &str) -> Color {
    let [r, g, b] = parse_hex_rgb(hex);
    Color::from_rgb(r, g, b)
}

/// Returns a subtle translucent tint of any color for badges and highlights.
pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}
