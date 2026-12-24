//! Entry point for ChronoCOSMIC.
//!
//! Configures the initial window size and minimum bounds, then hands control to
//! `libcosmic`, which automatically loads the user's Pop!_OS COSMIC light/dark
//! theme, accent color, font, and Wayland/X11 window integration.

mod app;
mod db;
mod notifications;
mod views;

use cosmic::app::Settings;
use cosmic::iced::{Limits, Size};

fn main() -> cosmic::iced::Result {
    let settings = Settings::default()
        .size(Size::new(1080.0, 700.0))
        .size_limits(Limits::NONE.min_width(820.0).min_height(540.0));

    cosmic::app::run::<app::ChronoApp>(settings, ())
}
