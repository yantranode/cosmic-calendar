//! Read-only Event Detail modal shown when clicking any saved event in the agenda.
//!
//! Displays full event details (title, date, time range, category tag, calendar
//! account, location/notes, and notification status) with one-click Edit and Delete.

use crate::app::Message;
use crate::db::{AppSettings, CalendarAccount, Event};
use crate::notifications::format_time;
use crate::views::{hex_color, tag_color, with_alpha};
use cosmic::Element;
use cosmic::iced::border::Radius;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, button, column, container, dialog, row, text};

/// Renders the Event Detail modal dialog.
pub fn view<'a>(
    event: &'a Event,
    calendar: Option<&'a CalendarAccount>,
    settings: &'a AppSettings,
) -> Element<'a, Message> {
    let accent = tag_color(event.tag);

    let tag_badge = container(
        text::caption(event.tag.label()).class(cosmic::theme::Text::Color(accent)),
    )
    .padding([3, 10])
    .class(cosmic::theme::Container::custom(move |_| {
        cosmic::iced::widget::container::Style {
            background: Some(Background::Color(with_alpha(accent, 0.16))),
            border: Border {
                radius: Radius::from(999.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        }
    }));

    let mut badges = row::with_capacity(2)
        .spacing(8)
        .align_y(Alignment::Center)
        .push(tag_badge);

    if let Some(cal) = calendar {
        let cal_color = hex_color(&cal.color_hex);
        let cal_badge = container(
            row::with_capacity(2)
                .spacing(6)
                .align_y(Alignment::Center)
                .push(
                    container(widget::space().width(7.0).height(7.0)).class(
                        cosmic::theme::Container::custom(move |_| {
                            cosmic::iced::widget::container::Style {
                                background: Some(Background::Color(cal_color)),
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
                .push(text::caption(&cal.name)),
        )
        .padding([3, 10])
        .class(cosmic::theme::Container::custom(soft_pill_style));

        badges = badges.push(cal_badge);
    }

    let date_label = event.date.format("%A, %B %-d, %Y").to_string();
    let time_label = match event.end_time {
        Some(end) => format!(
            "{} – {}",
            format_time(event.start_time, settings.use_24h_time),
            format_time(end, settings.use_24h_time)
        ),
        None => format_time(event.start_time, settings.use_24h_time),
    };

    let notify_status = if !event.notify_enabled {
        "Notifications muted for this event.".to_string()
    } else if !settings.notifications_enabled {
        "Desktop notifications are turned off in Settings.".to_string()
    } else if event.start_notified {
        "Scheduled alarm sent.".to_string()
    } else if event.notified {
        "Early heads-up sent • alarm set for start time.".to_string()
    } else if settings.event_lead_minutes == 0 {
        "Alarm set for event start time.".to_string()
    } else {
        format!(
            "Heads-up {} min before + alarm at start time.",
            settings.event_lead_minutes
        )
    };

    let mut content = column::with_capacity(5)
        .spacing(12)
        .width(Length::Fill)
        .push(badges)
        .push(info_row("Date", date_label))
        .push(info_row("Time", time_label))
        .push(info_row("Alert", notify_status));

    if let Some(ref notes) = event.location_notes
        && !notes.trim().is_empty()
    {
        content = content.push(
            column::with_capacity(2)
                .spacing(5)
                .push(
                    text::caption_heading("LOCATION / NOTES")
                        .class(cosmic::theme::Text::Custom(muted_text)),
                )
                .push(
                    container(text::body(notes.trim()))
                        .width(Length::Fill)
                        .padding([10, 12])
                        .class(cosmic::theme::Container::custom(notes_box_style)),
                ),
        );
    }

    dialog()
        .title(&event.title)
        .width(Length::Fixed(500.0))
        .control(content)
        .tertiary_action(
            button::destructive("Delete").on_press(Message::DeleteEvent(event.id)),
        )
        .secondary_action(
            button::standard("Close").on_press(Message::CloseEventDetail),
        )
        .primary_action(
            button::suggested("Edit").on_press(Message::OpenEditEvent(event.id)),
        )
        .into()
}

fn info_row<'a>(label: &'static str, value: String) -> Element<'a, Message> {
    row::with_capacity(2)
        .spacing(12)
        .align_y(Alignment::Center)
        .push(
            container(
                text::caption_heading(label).class(cosmic::theme::Text::Custom(muted_text)),
            )
            .width(Length::Fixed(58.0)),
        )
        .push(text::body(value))
        .into()
}

fn soft_pill_style(theme: &cosmic::Theme) -> cosmic::iced::widget::container::Style {
    let on_bg = Color::from(theme.cosmic().on_bg_color());
    cosmic::iced::widget::container::Style {
        background: Some(Background::Color(with_alpha(on_bg, 0.06))),
        border: Border {
            radius: Radius::from(999.0),
            width: 1.0,
            color: with_alpha(on_bg, 0.12),
        },
        ..Default::default()
    }
}

fn notes_box_style(theme: &cosmic::Theme) -> cosmic::iced::widget::container::Style {
    let on_bg = Color::from(theme.cosmic().on_bg_color());
    cosmic::iced::widget::container::Style {
        background: Some(Background::Color(with_alpha(on_bg, 0.04))),
        border: Border {
            radius: Radius::from(10.0),
            width: 1.0,
            color: with_alpha(on_bg, 0.10),
        },
        ..Default::default()
    }
}

fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.62)),
        ..Default::default()
    }
}
