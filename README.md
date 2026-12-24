<p align="center">
  <img src="data/icons/hicolor/scalable/apps/com.local.ChronoCOSMIC.svg" alt="ChronoCOSMIC app icon" width="96" />
</p>

<h1 align="center">ChronoCOSMIC</h1>

<p align="center">
  A minimalist, native calendar and reminders desktop app for Pop!_OS COSMIC built with Rust, <code>libcosmic</code>, and local SQLite storage.
</p>

## Screenshots

### Dark Theme — Month View & Agenda
![ChronoCOSMIC Month View and Selected Day Agenda in dark theme on Pop!_OS COSMIC](docs/screenshots/month-view-dark.png)

### Light Theme — Settings Modal
![ChronoCOSMIC in light theme showing the Settings dialog with appearance, calendar accounts, and notification controls](docs/screenshots/month-view-light-settings.png)

## Features

- **Native Pop!_OS COSMIC UI** — Clean two-pane layout with generous whitespace, rounded borders, and automatic inheritance of your system light/dark theme and accent color.
- **Month View Grid** — Interactive 6×7 calendar with hover states, an accented pill for Today, Previous/Next month and Today buttons, colored dots for events/reminders, and a Sunday/Monday start-of-week option.
- **Selected Day Agenda** — Chronological event cards with category color stripes (`Work`, `Personal`, `Health`, `Errand`) and checkable reminders with native strikethrough formatting when completed.
- **Event Detail & CRUD Modals** — Click any saved event to view its full details (date, time range, tag, calendar account, location/notes, and alert status), or create, edit, and delete events and reminders from a centered COSMIC dialog.
- **Local Calendar Accounts** — Create multiple offline calendar accounts with custom names, optional labels/emails, and color presets; toggle visibility from Settings or quick filter pills beneath the calendar grid.
- **Live Theme Switcher** — Switch instantly between **System**, **Light**, and **Dark** themes inside Settings without restarting.
- **Two-Stage Desktop Notifications & Alarms** — Background timer checks every 5 seconds while the app is running and fires (1) an early heads-up at your configured lead time (`5`–`60` min before) plus (2) a crisp on-time **Starting now** alarm at the event's scheduled start time—without spamming right after you click Save. Includes optional PipeWire alarm sounds (`pw-play` / `paplay` / `aplay`), persistent critical alarms, per-event/reminder mute checkboxes, sound preview, and a **Test Notification & Alarm** button.
- **Global Search** — Search instantly across all dates by event title, location/notes, or reminder title directly from the agenda pane and jump straight to the matching item.
- **Keyboard Shortcuts** — `Ctrl+N` to add a new event or reminder, `Ctrl+T` to jump to Today, `Ctrl+,` to open Settings, and `Esc` to close dialogs or clear search.
- **`.ics` Backup Export** — Export all saved events (`VEVENT`) and reminders (`VTODO`) to a standard RFC 5545 `.ics` file from Settings.
- **12-Hour / 24-Hour Time** — Toggle time display across the agenda and notifications.
- **Zero Cloud Dependency** — Runs 100% offline with bundled SQLite (`rusqlite`).

## Dependencies & Installation

Install the required build tools and system libraries on Pop!_OS:

```bash
sudo apt install just libwayland-dev libxkbcommon-dev pkg-config rust-all libsqlite3-dev
```

Build and install ChronoCOSMIC into your user launcher (`~/.local/bin/` and `~/.local/share/applications/`):

```bash
just build
just install
```

Other helpful commands:

```bash
just run        # Run directly from source
just check      # Type-check with cargo check
just test       # Run SQLite, settings, account, and notification window tests
just uninstall  # Remove binary, icon, and desktop entry (keeps your calendar.db)
```

> **Note:** Desktop notifications and alarm sounds fire while ChronoCOSMIC is running (open or minimized).

## Data Storage

All events, reminders, local calendar accounts, and preferences are stored offline in a single SQLite database inside your standard XDG data directory:

```text
~/.local/share/chronocosmic/calendar.db
```

## Credits & License

Built with [Google Antigravity](https://antigravity.google) using Rust and System76's [`libcosmic`](https://github.com/pop-os/libcosmic).

Dual-licensed under either of:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
