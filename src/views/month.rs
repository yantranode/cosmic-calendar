//! Left-pane Month View calendar grid.
//!
//! Renders:
//! - Month/Year header with "Today", Previous Month, and Next Month controls.
//! - Weekday labels (Sun through Sat).
//! - A clean 6×7 grid of clickable day cells with hover states, a solid accent
//!   pill for "Today", a soft outlined highlight for the selected day, and small
//!   colored dots indicating events and reminders.
//! - A compact tag color legend along the bottom.

use crate::app::Message;
use crate::db::{CalendarAccount, DaySummary, EventTag};
use crate::views::{hex_color, tag_color, with_alpha};
use chrono::{Datelike, Duration, NaiveDate};
use cosmic::Element;
use cosmic::iced::border::Radius;
use cosmic::iced::{Alignment, Background, Color, Length, Padding};
use cosmic::widget::{self, button, column, container, icon, row, text};
use std::collections::HashMap;

const WEEKDAYS_SUN: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const WEEKDAYS_MON: [&str; 7] = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];

/// Builds the full left-pane Month View panel.
pub fn view<'a>(
    displayed_year: i32,
    displayed_month: u32,
    today: NaiveDate,
    selected_date: NaiveDate,
    week_starts_monday: bool,
    calendars: &'a [CalendarAccount],
    summaries: &'a HashMap<NaiveDate, DaySummary>,
) -> Element<'a, Message> {
    let first_of_month = NaiveDate::from_ymd_opt(displayed_year, displayed_month, 1)
        .expect("displayed year/month is always valid");

    let month_title = first_of_month.format("%B %Y").to_string();

    // Top bar: Month title on the left, navigation buttons on the right.
    let header = row::with_capacity(4)
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text::title2(month_title))
        .push(widget::space::horizontal())
        .push(
            button::standard("Today")
                .on_press(Message::GoToday)
                .padding([6, 14]),
        )
        .push(
            button::icon(icon::from_name("go-previous-symbolic"))
                .on_press(Message::PrevMonth)
                .tooltip("Previous month"),
        )
        .push(
            button::icon(icon::from_name("go-next-symbolic"))
                .on_press(Message::NextMonth)
                .tooltip("Next month"),
        );

    // Weekday column headers (SUN..SAT or MON..SUN based on Settings).
    let weekdays = if week_starts_monday {
        WEEKDAYS_MON
    } else {
        WEEKDAYS_SUN
    };
    let mut weekday_row = row::with_capacity(7).spacing(4);
    for day_name in weekdays {
        weekday_row = weekday_row.push(
            container(
                text::caption_heading(day_name).class(cosmic::theme::Text::Custom(muted_text)),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .padding([6, 0]),
        );
    }

    // Build 6 fixed rows × 7 columns so the calendar height never jumps between months.
    let (grid_start, _) = month_grid_bounds(displayed_year, displayed_month, week_starts_monday);
    let mut grid = column::with_capacity(6).spacing(6).height(Length::Fill);

    for week in 0..6 {
        let mut week_row = row::with_capacity(7)
            .spacing(6)
            .height(Length::Fill);

        for weekday in 0..7 {
            let cell_date = grid_start + Duration::days(week * 7 + weekday);
            let in_current_month =
                cell_date.year() == displayed_year && cell_date.month() == displayed_month;
            let is_today = cell_date == today;
            let is_selected = cell_date == selected_date;
            let summary = summaries.get(&cell_date);

            week_row = week_row.push(day_cell(
                cell_date,
                in_current_month,
                is_today,
                is_selected,
                summary,
            ));
        }

        grid = grid.push(week_row);
    }

    // Compact legend showing what each dot color means.
    let mut legend = row::with_capacity(EventTag::ALL.len() + 1)
        .spacing(14)
        .align_y(Alignment::Center);

    for tag in EventTag::ALL {
        legend = legend.push(
            row::with_capacity(2)
                .spacing(6)
                .align_y(Alignment::Center)
                .push(dot(tag_color(tag), 7.0))
                .push(text::caption(tag.label()).class(cosmic::theme::Text::Custom(muted_text))),
        );
    }
    legend = legend.push(
        row::with_capacity(2)
            .spacing(6)
            .align_y(Alignment::Center)
            .push(reminder_dot(true))
            .push(text::caption("Reminder").class(cosmic::theme::Text::Custom(muted_text))),
    );

    let mut panel_content = column::with_capacity(7)
        .spacing(14)
        .height(Length::Fill)
        .push(header)
        .push(widget::divider::horizontal::light())
        .push(weekday_row)
        .push(grid)
        .push(widget::divider::horizontal::light());

    // Quick account visibility pills when the user has multiple calendar accounts.
    if calendars.len() > 1 {
        let mut cal_strip = row::with_capacity(calendars.len() + 1)
            .spacing(8)
            .align_y(Alignment::Center)
            .push(text::caption_heading("CALENDARS").class(cosmic::theme::Text::Custom(muted_text)));

        for cal in calendars {
            let color = hex_color(&cal.color_hex);
            let is_vis = cal.visible;
            let cal_id = cal.id;
            let chip_content = row::with_capacity(2)
                .spacing(6)
                .align_y(Alignment::Center)
                .push(dot(if is_vis { color } else { with_alpha(color, 0.25) }, 7.0))
                .push(text::caption(&cal.name).class(cosmic::theme::Text::Custom(if is_vis {
                    normal_text
                } else {
                    dim_text
                })));

            cal_strip = cal_strip.push(
                button::custom(chip_content)
                    .on_press(Message::ToggleCalendarVisible {
                        id: cal_id,
                        visible: !is_vis,
                    })
                    .padding([4, 10])
                    .class(account_pill_button_class(color, is_vis)),
            );
        }

        panel_content = panel_content.push(
            container(cal_strip)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        );
    }

    panel_content = panel_content.push(
        container(legend)
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .padding([2, 0]),
    );

    // Wrap in a softly rounded native COSMIC Primary container.
    container(panel_content)
        .class(cosmic::theme::Container::Primary)
        .padding(22)
        .width(Length::FillPortion(6))
        .height(Length::Fill)
        .into()
}

/// Returns the first and last dates shown on the 6×7 calendar grid for a given month.
/// Covers 42 consecutive days starting on either Sunday or Monday.
pub fn month_grid_bounds(year: i32, month: u32, week_starts_monday: bool) -> (NaiveDate, NaiveDate) {
    let first_of_month = NaiveDate::from_ymd_opt(year, month, 1)
        .expect("displayed year/month is always valid");
    let offset = if week_starts_monday {
        i64::from(first_of_month.weekday().num_days_from_monday())
    } else {
        i64::from(first_of_month.weekday().num_days_from_sunday())
    };
    let start = first_of_month - Duration::days(offset);
    let end = start + Duration::days(41);
    (start, end)
}

/// Renders one clickable day cell with day number pill and event/reminder dots.
fn day_cell<'a>(
    date: NaiveDate,
    in_current_month: bool,
    is_today: bool,
    is_selected: bool,
    summary: Option<&'a DaySummary>,
) -> Element<'a, Message> {
    let number_label = date.day().to_string();

    // Today gets a solid accent pill around the day number.
    let day_badge: Element<'a, Message> = if is_today {
        container(
            text::body(number_label)
                .class(cosmic::theme::Text::Custom(on_accent_text))
                .size(14),
        )
        .padding([4, 9])
        .class(cosmic::theme::Container::custom(|theme| {
            let accent = Color::from(theme.cosmic().accent_color());
            cosmic::iced::widget::container::Style {
                background: Some(Background::Color(accent)),
                border: cosmic::iced::Border {
                    radius: Radius::from(999.0),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            }
        }))
        .into()
    } else if in_current_month {
        container(text::body(number_label).size(14))
            .padding([4, 9])
            .into()
    } else {
        container(
            text::body(number_label)
                .class(cosmic::theme::Text::Custom(dim_text))
                .size(14),
        )
        .padding([4, 9])
        .into()
    };

    // Row of small indicator dots for events and reminders on this day.
    let mut dots_row = row::with_capacity(5)
        .spacing(4)
        .align_y(Alignment::Center);

    if let Some(info) = summary {
        for &tag in info.event_tags.iter().take(4) {
            dots_row = dots_row.push(dot(tag_color(tag), 6.0));
        }
        if info.has_open_reminder {
            dots_row = dots_row.push(reminder_dot(true));
        } else if info.has_done_reminder {
            dots_row = dots_row.push(reminder_dot(false));
        }
    }

    let inner = column::with_capacity(3)
        .align_x(Alignment::Center)
        .spacing(6)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(day_badge)
        .push(widget::space::vertical())
        .push(
            container(dots_row)
                .height(Length::Fixed(10.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        );

    button::custom(inner)
        .on_press(Message::SelectDate(date))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from([8, 6]))
        .class(day_cell_button_class(is_selected, is_today, in_current_month))
        .into()
}

/// Small solid circle used to indicate an event's color tag.
fn dot<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(widget::space().width(size).height(size))
        .class(cosmic::theme::Container::custom(move |_| {
            cosmic::iced::widget::container::Style {
                background: Some(Background::Color(color)),
                border: cosmic::iced::Border {
                    radius: Radius::from(size / 2.0),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            }
        }))
        .into()
}

/// Small dot for reminders: outlined accent ring when open, faint filled dot when all done.
fn reminder_dot<'a>(is_open: bool) -> Element<'a, Message> {
    let size = 6.0;
    container(widget::space().width(size).height(size))
        .class(cosmic::theme::Container::custom(move |theme| {
            let accent = Color::from(theme.cosmic().accent_color());
            if is_open {
                cosmic::iced::widget::container::Style {
                    background: Some(Background::Color(Color::TRANSPARENT)),
                    border: cosmic::iced::Border {
                        radius: Radius::from(size / 2.0),
                        width: 1.5,
                        color: accent,
                    },
                    ..Default::default()
                }
            } else {
                let muted = with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.28);
                cosmic::iced::widget::container::Style {
                    background: Some(Background::Color(muted)),
                    border: cosmic::iced::Border {
                        radius: Radius::from(size / 2.0),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..Default::default()
                }
            }
        }))
        .into()
}

/// Native COSMIC button styling for day cells with subtle hover and selection states.
fn day_cell_button_class(
    is_selected: bool,
    is_today: bool,
    in_current_month: bool,
) -> cosmic::theme::Button {
    let style_fn = move |theme: &cosmic::Theme, hovered: bool, pressed: bool| {
        let cosmic = theme.cosmic();
        let accent = Color::from(cosmic.accent_color());
        let on_bg = Color::from(cosmic.on_bg_color());
        let hover_bg = if cosmic.is_dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.07)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.05)
        };
        let press_bg = if cosmic.is_dark {
            Color::from_rgba(1.0, 1.0, 1.0, 0.12)
        } else {
            Color::from_rgba(0.0, 0.0, 0.0, 0.09)
        };

        let background = if is_selected {
            Some(Background::Color(with_alpha(accent, if pressed { 0.26 } else if hovered { 0.21 } else { 0.15 })))
        } else if pressed {
            Some(Background::Color(press_bg))
        } else if hovered {
            Some(Background::Color(hover_bg))
        } else if in_current_month {
            Some(Background::Color(with_alpha(on_bg, 0.02)))
        } else {
            None
        };

        let (border_width, border_color) = if is_selected {
            (1.5, with_alpha(accent, 0.85))
        } else if is_today {
            (1.0, with_alpha(accent, 0.45))
        } else if hovered {
            (1.0, with_alpha(on_bg, 0.12))
        } else {
            (1.0, with_alpha(on_bg, if in_current_month { 0.05 } else { 0.0 }))
        };

        button::Style {
            background,
            border_radius: Radius::from(12.0),
            border_width,
            border_color,
            text_color: Some(on_bg),
            ..button::Style::new()
        }
    };

    cosmic::theme::Button::Custom {
        active: Box::new(move |_, theme| style_fn(theme, false, false)),
        disabled: Box::new(move |theme| style_fn(theme, false, false)),
        hovered: Box::new(move |_, theme| style_fn(theme, true, false)),
        pressed: Box::new(move |_, theme| style_fn(theme, true, true)),
    }
}

fn account_pill_button_class(color: Color, visible: bool) -> cosmic::theme::Button {
    let style_fn = move |theme: &cosmic::Theme, hovered: bool| {
        let on_bg = Color::from(theme.cosmic().on_bg_color());
        button::Style {
            background: Some(Background::Color(if visible {
                with_alpha(color, if hovered { 0.20 } else { 0.12 })
            } else if hovered {
                with_alpha(on_bg, 0.08)
            } else {
                with_alpha(on_bg, 0.03)
            })),
            border_radius: Radius::from(999.0),
            border_width: 1.0,
            border_color: if visible {
                with_alpha(color, 0.55)
            } else {
                with_alpha(on_bg, 0.12)
            },
            text_color: Some(on_bg),
            ..button::Style::new()
        }
    };

    cosmic::theme::Button::Custom {
        active: Box::new(move |_, theme| style_fn(theme, false)),
        disabled: Box::new(move |theme| style_fn(theme, false)),
        hovered: Box::new(move |_, theme| style_fn(theme, true)),
        pressed: Box::new(move |_, theme| style_fn(theme, true)),
    }
}

fn normal_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(Color::from(theme.cosmic().on_bg_color())),
        ..Default::default()
    }
}

fn on_accent_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(Color::from(theme.cosmic().accent.on)),
        ..Default::default()
    }
}

fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.62)),
        ..Default::default()
    }
}

fn dim_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.34)),
        ..Default::default()
    }
}
