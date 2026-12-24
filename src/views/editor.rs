//! Modal editor dialog for creating, editing, and deleting events and reminders.
//!
//! Renders inside `Application::dialog()` using native `libcosmic` `Dialog`,
//! `text_input`, and button components so it automatically inherits COSMIC's
//! rounded corners, spacing, light/dark surface, and accent color.

use crate::app::Message;
use crate::db::{CalendarAccount, Event, EventTag, NewEvent, NewReminder, Reminder};
use crate::views::{tag_color, with_alpha};
use chrono::{NaiveDate, NaiveTime};
use cosmic::Element;
use cosmic::iced::border::Radius;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{button, checkbox, column, container, dialog, dropdown, row, text, text_input};

/// Whether the editor form is currently working with an Event or a Reminder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Event,
    Reminder,
}

/// Holds the in-progress form fields while the modal dialog is open.
#[derive(Debug, Clone)]
pub struct EditorState {
    pub kind: ItemKind,
    /// `Some(id)` when editing an existing database row; `None` when creating a new item.
    pub editing_id: Option<i64>,
    pub calendar_id: i64,
    pub title: String,
    pub date_text: String,
    pub start_time_text: String,
    pub end_time_text: String,
    pub location_notes: String,
    pub tag: EventTag,
    pub notify_enabled: bool,
    pub error: Option<String>,
}

impl EditorState {
    /// Opens a blank creation dialog pre-filled with the currently selected date.
    pub fn new_item(default_date: NaiveDate, default_calendar_id: i64) -> Self {
        Self {
            kind: ItemKind::Event,
            editing_id: None,
            calendar_id: default_calendar_id,
            title: String::new(),
            date_text: default_date.format("%Y-%m-%d").to_string(),
            start_time_text: "09:00".to_string(),
            end_time_text: "10:00".to_string(),
            location_notes: String::new(),
            tag: EventTag::Work,
            notify_enabled: true,
            error: None,
        }
    }

    /// Opens the dialog pre-filled with an existing event.
    pub fn from_event(event: &Event) -> Self {
        Self {
            kind: ItemKind::Event,
            editing_id: Some(event.id),
            calendar_id: event.calendar_id,
            title: event.title.clone(),
            date_text: event.date.format("%Y-%m-%d").to_string(),
            start_time_text: event.start_time.format("%H:%M").to_string(),
            end_time_text: event
                .end_time
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_default(),
            location_notes: event.location_notes.clone().unwrap_or_default(),
            tag: event.tag,
            notify_enabled: event.notify_enabled,
            error: None,
        }
    }

    /// Opens the dialog pre-filled with an existing reminder.
    pub fn from_reminder(reminder: &Reminder) -> Self {
        Self {
            kind: ItemKind::Reminder,
            editing_id: Some(reminder.id),
            calendar_id: reminder.calendar_id,
            title: reminder.title.clone(),
            date_text: reminder.due_date.format("%Y-%m-%d").to_string(),
            start_time_text: reminder
                .due_time
                .map(|t| t.format("%H:%M").to_string())
                .unwrap_or_default(),
            end_time_text: String::new(),
            location_notes: String::new(),
            tag: EventTag::Personal,
            notify_enabled: reminder.notify_enabled,
            error: None,
        }
    }

    /// Validates the event fields and converts them into a `NewEvent` ready for SQLite.
    pub fn validate_event(&self) -> Result<NewEvent, String> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Please enter a title.".into());
        }

        let date = parse_date(&self.date_text)?;
        let start_time = parse_time(&self.start_time_text, "start time")?;

        let end_raw = self.end_time_text.trim();
        let end_time = if end_raw.is_empty() {
            None
        } else {
            let parsed = parse_time(end_raw, "end time")?;
            if parsed < start_time {
                return Err("End time must be after start time.".into());
            }
            Some(parsed)
        };

        let notes = self.location_notes.trim();
        Ok(NewEvent {
            calendar_id: self.calendar_id,
            title: title.to_string(),
            date,
            start_time,
            end_time,
            location_notes: if notes.is_empty() {
                None
            } else {
                Some(notes.to_string())
            },
            tag: self.tag,
            notify_enabled: self.notify_enabled,
        })
    }

    /// Validates the reminder fields and converts them into a `NewReminder` ready for SQLite.
    pub fn validate_reminder(&self) -> Result<NewReminder, String> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err("Please enter a reminder title.".into());
        }

        let due_date = parse_date(&self.date_text)?;
        let time_raw = self.start_time_text.trim();
        let due_time = if time_raw.is_empty() {
            None
        } else {
            Some(parse_time(time_raw, "due time")?)
        };

        Ok(NewReminder {
            calendar_id: self.calendar_id,
            title: title.to_string(),
            due_date,
            due_time,
            notify_enabled: self.notify_enabled,
        })
    }
}

/// Builds the modal COSMIC dialog widget from the active `EditorState`.
pub fn view<'a>(
    state: &'a EditorState,
    calendars: &'a [CalendarAccount],
) -> Element<'a, Message> {
    let is_editing = state.editing_id.is_some();
    let heading = match (is_editing, state.kind) {
        (false, ItemKind::Event) => "New Event",
        (false, ItemKind::Reminder) => "New Reminder",
        (true, ItemKind::Event) => "Edit Event",
        (true, ItemKind::Reminder) => "Edit Reminder",
    };

    let mut form = column::with_capacity(7).spacing(14).width(Length::Fill);

    // Show Event / Reminder switcher when creating a new item.
    if !is_editing {
        let switcher = row::with_capacity(2)
            .spacing(8)
            .push(kind_tab_button("Event", ItemKind::Event, state.kind))
            .push(kind_tab_button("Reminder", ItemKind::Reminder, state.kind));
        form = form.push(switcher);
    }

    // Title input
    form = form.push(labeled_field(
        "Title",
        text_input(
            if state.kind == ItemKind::Event {
                "e.g. Team standup"
            } else {
                "e.g. Buy groceries"
            },
            &state.title,
        )
        .on_input(Message::EditorTitleChanged)
        .on_submit(|_| Message::SaveEditor),
    ));

    // Date and time fields
    match state.kind {
        ItemKind::Event => {
            form = form.push(
                row::with_capacity(3)
                    .spacing(10)
                    .push(labeled_field(
                        "Date (YYYY-MM-DD)",
                        text_input("2026-12-24", &state.date_text)
                            .on_input(Message::EditorDateChanged),
                    ))
                    .push(labeled_field(
                        "Start (HH:MM)",
                        text_input("09:00", &state.start_time_text)
                            .on_input(Message::EditorStartTimeChanged),
                    ))
                    .push(labeled_field(
                        "End (optional)",
                        text_input("10:00", &state.end_time_text)
                            .on_input(Message::EditorEndTimeChanged),
                    )),
            );

            // Tag selector pills
            let mut tags_row = row::with_capacity(4).spacing(8);
            for tag in EventTag::ALL {
                tags_row = tags_row.push(tag_chip(tag, state.tag == tag));
            }
            form = form.push(labeled_field("Tag", tags_row));

            // Optional location / notes
            form = form.push(labeled_field(
                "Location / Notes (optional)",
                text_input("Office, Zoom link, or notes...", &state.location_notes)
                    .on_input(Message::EditorNotesChanged)
                    .on_submit(|_| Message::SaveEditor),
            ));
        }
        ItemKind::Reminder => {
            form = form.push(
                row::with_capacity(2)
                    .spacing(10)
                    .push(labeled_field(
                        "Due Date (YYYY-MM-DD)",
                        text_input("2026-12-24", &state.date_text)
                            .on_input(Message::EditorDateChanged),
                    ))
                    .push(labeled_field(
                        "Time (optional, HH:MM)",
                        text_input("14:30", &state.start_time_text)
                            .on_input(Message::EditorStartTimeChanged),
                    )),
            );
        }
    }

    // Calendar account dropdown (only shown once at least one account exists).
    if !calendars.is_empty() {
        let cal_names: Vec<String> = calendars.iter().map(|c| c.name.clone()).collect();
        let cal_ids: Vec<i64> = calendars.iter().map(|c| c.id).collect();
        let selected_cal = calendars
            .iter()
            .position(|c| c.id == state.calendar_id)
            .or(Some(0));

        form = form.push(labeled_field(
            "Calendar Account",
            dropdown(cal_names, selected_cal, move |idx| {
                Message::EditorCalendarChanged(cal_ids[idx])
            })
            .width(Length::Fill),
        ));
    }

    // Per-item notification & alarm toggle.
    form = form.push(
        row::with_capacity(2)
            .spacing(10)
            .align_y(Alignment::Center)
            .push(
                checkbox(state.notify_enabled)
                    .size(18)
                    .on_toggle(Message::EditorNotifyToggled),
            )
            .push(text::body(if state.kind == ItemKind::Event {
                "Enable desktop notification & alarm for this event"
            } else {
                "Notify when this reminder is due"
            })),
    );

    // Inline validation error (if any).
    if let Some(ref err) = state.error {
        form = form.push(text::caption(err).class(cosmic::theme::Text::Custom(error_text)));
    }

    let mut dlg = dialog()
        .title(heading)
        .width(Length::Fixed(520.0))
        .control(form)
        .secondary_action(
            button::standard("Cancel").on_press(Message::CloseEditor),
        )
        .primary_action(
            button::suggested(if is_editing { "Save Changes" } else { "Create" })
                .on_press(Message::SaveEditor),
        );

    if is_editing {
        dlg = dlg.tertiary_action(
            button::destructive("Delete").on_press(Message::DeleteFromEditor),
        );
    }

    dlg.into()
}

fn labeled_field<'a>(
    label: &'static str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    column::with_capacity(2)
        .spacing(5)
        .width(Length::Fill)
        .push(text::caption_heading(label).class(cosmic::theme::Text::Custom(muted_text)))
        .push(control.into())
        .into()
}

fn kind_tab_button<'a>(
    label: &'static str,
    kind: ItemKind,
    active: ItemKind,
) -> Element<'a, Message> {
    let selected = kind == active;
    if selected {
        button::suggested(label)
            .on_press(Message::EditorKindChanged(kind))
            .width(Length::Fill)
            .padding([7, 14])
            .into()
    } else {
        button::standard(label)
            .on_press(Message::EditorKindChanged(kind))
            .width(Length::Fill)
            .padding([7, 14])
            .into()
    }
}

fn tag_chip<'a>(tag: EventTag, selected: bool) -> Element<'a, Message> {
    let color = tag_color(tag);
    let content = row::with_capacity(2)
        .spacing(6)
        .align_y(Alignment::Center)
        .push(
            container(cosmic::widget::space().width(8.0).height(8.0)).class(
                cosmic::theme::Container::custom(move |_| {
                    cosmic::iced::widget::container::Style {
                        background: Some(Background::Color(color)),
                        border: Border {
                            radius: Radius::from(4.0),
                            width: 0.0,
                            color: Color::TRANSPARENT,
                        },
                        ..Default::default()
                    }
                }),
            ),
        )
        .push(text::caption(tag.label()));

    let style_fn = move |theme: &cosmic::Theme, hovered: bool| {
        let on_bg = Color::from(theme.cosmic().on_bg_color());
        button::Style {
            background: Some(Background::Color(if selected {
                with_alpha(color, 0.22)
            } else if hovered {
                with_alpha(on_bg, 0.08)
            } else {
                with_alpha(on_bg, 0.03)
            })),
            border_radius: Radius::from(999.0),
            border_width: if selected { 1.5 } else { 1.0 },
            border_color: if selected {
                color
            } else {
                with_alpha(on_bg, 0.14)
            },
            text_color: Some(on_bg),
            ..button::Style::new()
        }
    };

    button::custom(content)
        .on_press(Message::EditorTagChanged(tag))
        .padding([6, 12])
        .class(cosmic::theme::Button::Custom {
            active: Box::new(move |_, theme| style_fn(theme, false)),
            disabled: Box::new(move |theme| style_fn(theme, false)),
            hovered: Box::new(move |_, theme| style_fn(theme, true)),
            pressed: Box::new(move |_, theme| style_fn(theme, true)),
        })
        .into()
}

fn parse_date(raw: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| "Date must use YYYY-MM-DD format (e.g. 2026-12-24).".into())
}

fn parse_time(raw: &str, field_name: &str) -> Result<NaiveTime, String> {
    NaiveTime::parse_from_str(raw.trim(), "%H:%M")
        .map_err(|_| format!("Enter a valid 24-hour {field_name} (HH:MM, e.g. 14:30)."))
}

fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.65)),
        ..Default::default()
    }
}

fn error_text(_theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgb(0.90, 0.30, 0.28)),
        ..Default::default()
    }
}
