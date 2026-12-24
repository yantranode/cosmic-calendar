//! Right-pane Selected Day Agenda view.
//!
//! Displays:
//! - The selected date clearly at the top alongside a "+ Add" button.
//! - Events for that day in chronological order, each with a tag color stripe,
//!   time range, category pill, optional location/notes, and edit/delete buttons.
//! - Reminders / tasks for that day with checkable checkboxes and true
//!   strikethrough text when completed.

use crate::app::Message;
use crate::db::{CalendarAccount, Event, Reminder};
use crate::notifications::format_time;
use crate::views::{hex_color, tag_color, with_alpha};
use chrono::NaiveDate;
use cosmic::Element;
use cosmic::iced::border::Radius;
use cosmic::iced::widget::{rich_text, span};
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{
    self, button, checkbox, column, container, icon, row, scrollable, text, text_input,
};

/// Builds the right-pane Selected Day Agenda panel (or global search results when searching).
pub fn view<'a>(
    selected_date: NaiveDate,
    today: NaiveDate,
    use_24h_time: bool,
    calendars: &'a [CalendarAccount],
    events: &'a [Event],
    reminders: &'a [Reminder],
    search_query: &'a str,
    search_events: &'a [Event],
    search_reminders: &'a [Reminder],
) -> Element<'a, Message> {
    let day_subtitle = if selected_date == today {
        format!("Today • {}", selected_date.format("%A"))
    } else {
        selected_date.format("%A").to_string()
    };
    let date_heading = selected_date.format("%B %-d, %Y").to_string();

    // Header: selected date on the left, "+ Add" button on the right.
    let header = row::with_capacity(2)
        .align_y(Alignment::Center)
        .spacing(12)
        .push(
            column::with_capacity(2)
                .spacing(2)
                .push(
                    text::caption_heading(day_subtitle)
                        .class(cosmic::theme::Text::Accent),
                )
                .push(text::title2(date_heading)),
        )
        .push(widget::space::horizontal())
        .push(
            button::suggested("+ Add")
                .on_press(Message::OpenCreateDialog)
                .padding([8, 16]),
        );

    // Compact global search bar across all dates.
    let mut search_bar = row::with_capacity(2)
        .spacing(6)
        .align_y(Alignment::Center)
        .push(
            text_input("Search all events & reminders...", search_query)
                .on_input(Message::SearchQueryChanged)
                .padding([7, 12]),
        );
    if !search_query.trim().is_empty() {
        search_bar = search_bar.push(
            button::icon(icon::from_name("edit-clear-symbolic"))
                .extra_small()
                .on_press(Message::ClearSearch)
                .tooltip("Clear search"),
        );
    }

    let is_searching = !search_query.trim().is_empty();

    // Body: global search results, empty state, or Events + Reminders sections.
    let body: Element<'a, Message> = if is_searching {
        if search_events.is_empty() && search_reminders.is_empty() {
            container(
                column::with_capacity(2)
                    .align_x(Alignment::Center)
                    .spacing(6)
                    .push(text::heading("No matches found"))
                    .push(
                        text::caption(format!("No events or reminders match \"{}\".", search_query.trim()))
                            .class(cosmic::theme::Text::Custom(muted_text)),
                    ),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .padding(24)
            .into()
        } else {
            let mut list = column::with_capacity(4).spacing(16).width(Length::Fill);

            if !search_events.is_empty() {
                let mut section = column::with_capacity(search_events.len() + 1).spacing(8);
                section = section.push(section_header("MATCHING EVENTS", search_events.len()));
                for event in search_events {
                    section = section.push(search_event_row(event, use_24h_time));
                }
                list = list.push(section);
            }

            if !search_reminders.is_empty() {
                let mut section = column::with_capacity(search_reminders.len() + 1).spacing(8);
                section =
                    section.push(section_header("MATCHING REMINDERS", search_reminders.len()));
                for reminder in search_reminders {
                    section = section.push(search_reminder_row(reminder, use_24h_time));
                }
                list = list.push(section);
            }

            scrollable(container(list).padding([4, 2]))
                .height(Length::Fill)
                .into()
        }
    } else if events.is_empty() && reminders.is_empty() {
        container(
            column::with_capacity(3)
                .align_x(Alignment::Center)
                .spacing(8)
                .push(
                    icon::from_name("x-office-calendar-symbolic")
                        .size(40)
                        .icon()
                        .class(cosmic::theme::Svg::custom(muted_svg)),
                )
                .push(text::heading("Nothing scheduled yet"))
                .push(
                    text::body("Click + Add to create an event or reminder for this day.")
                        .class(cosmic::theme::Text::Custom(muted_text)),
                ),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(24)
        .into()
    } else {
        let mut list = column::with_capacity(4).spacing(18).width(Length::Fill);

        // Events section
        if !events.is_empty() {
            let mut section = column::with_capacity(events.len() + 1).spacing(10);
            section = section.push(section_header("EVENTS", events.len()));
            for event in events {
                let cal = calendars.iter().find(|c| c.id == event.calendar_id);
                section = section.push(event_card(event, cal, calendars.len() > 1, use_24h_time));
            }
            list = list.push(section);
        }

        // Reminders section
        if !reminders.is_empty() {
            let mut section = column::with_capacity(reminders.len() + 1).spacing(8);
            section = section.push(section_header("REMINDERS", reminders.len()));
            for reminder in reminders {
                let cal = calendars.iter().find(|c| c.id == reminder.calendar_id);
                section = section.push(reminder_row(reminder, cal, calendars.len() > 1, use_24h_time));
            }
            list = list.push(section);
        }

        scrollable(container(list).padding([4, 2])).height(Length::Fill).into()
    };

    let panel_content = column::with_capacity(4)
        .spacing(14)
        .height(Length::Fill)
        .push(header)
        .push(search_bar)
        .push(widget::divider::horizontal::light())
        .push(body);

    container(panel_content)
        .class(cosmic::theme::Container::Primary)
        .padding(22)
        .width(Length::FillPortion(4))
        .height(Length::Fill)
        .into()
}

/// Small uppercase section label with an item count badge.
fn section_header<'a>(label: &'static str, count: usize) -> Element<'a, Message> {
    row::with_capacity(2)
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text::caption_heading(label).class(cosmic::theme::Text::Custom(muted_text)))
        .push(
            text::caption(format!("{count}"))
                .class(cosmic::theme::Text::Custom(muted_text)),
        )
        .into()
}

/// Card widget representing a single scheduled event.
/// Clicking the card opens its full Event Detail view; edit/delete buttons stay handy.
fn event_card<'a>(
    event: &'a Event,
    calendar: Option<&'a CalendarAccount>,
    show_calendar_name: bool,
    use_24h_time: bool,
) -> Element<'a, Message> {
    let accent = tag_color(event.tag);
    let time_text = match event.end_time {
        Some(end) => format!(
            "{} – {}",
            format_time(event.start_time, use_24h_time),
            format_time(end, use_24h_time)
        ),
        None => format_time(event.start_time, use_24h_time),
    };

    let tag_badge = container(
        text::caption(event.tag.label()).class(cosmic::theme::Text::Color(accent)),
    )
    .padding([2, 8])
    .class(cosmic::theme::Container::custom(move |_| {
        cosmic::iced::widget::container::Style {
            background: Some(Background::Color(with_alpha(accent, 0.14))),
            border: Border {
                radius: Radius::from(999.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        }
    }));

    let mut meta_row = row::with_capacity(3)
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text::caption(time_text).class(cosmic::theme::Text::Custom(muted_text)));

    if show_calendar_name
        && let Some(cal) = calendar
    {
        let cal_color = hex_color(&cal.color_hex);
        meta_row = meta_row
            .push(
                container(widget::space().width(6.0).height(6.0)).class(
                    cosmic::theme::Container::custom(move |_| {
                        cosmic::iced::widget::container::Style {
                            background: Some(Background::Color(cal_color)),
                            border: Border {
                                radius: Radius::from(3.0),
                                width: 0.0,
                                color: Color::TRANSPARENT,
                            },
                            ..Default::default()
                        }
                    }),
                ),
            )
            .push(text::caption(&cal.name).class(cosmic::theme::Text::Custom(muted_text)));
    }

    let mut details = column::with_capacity(3)
        .spacing(4)
        .width(Length::Fill)
        .push(
            row::with_capacity(2)
                .spacing(8)
                .align_y(Alignment::Center)
                .push(text::heading(&event.title))
                .push(widget::space::horizontal())
                .push(tag_badge),
        )
        .push(meta_row);

    if let Some(ref notes) = event.location_notes
        && !notes.trim().is_empty()
    {
        details = details.push(
            text::caption(notes.trim()).class(cosmic::theme::Text::Custom(muted_text)),
        );
    }

    // Left colored stripe distinguishing event categories cleanly.
    let color_bar = container(widget::space().width(4.0).height(Length::Fill))
        .class(cosmic::theme::Container::custom(move |_| {
            cosmic::iced::widget::container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    radius: Radius::from(4.0),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            }
        }));

    let clickable_body = button::custom(
        row::with_capacity(2)
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(color_bar)
            .push(details),
    )
    .on_press(Message::OpenEventDetail(event.id))
    .width(Length::Fill)
    .padding(0)
    .class(transparent_row_button());

    let actions = row::with_capacity(2)
        .spacing(2)
        .align_y(Alignment::Center)
        .push(
            button::icon(icon::from_name("document-edit-symbolic"))
                .extra_small()
                .on_press(Message::OpenEditEvent(event.id))
                .tooltip("Edit event"),
        )
        .push(
            button::icon(icon::from_name("user-trash-symbolic"))
                .extra_small()
                .on_press(Message::DeleteEvent(event.id))
                .tooltip("Delete event"),
        );

    let card_row = row::with_capacity(2)
        .spacing(8)
        .align_y(Alignment::Center)
        .push(clickable_body)
        .push(actions);

    container(card_row)
        .padding([12, 12])
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(item_card_style))
        .into()
}

/// Row widget representing a checkable reminder (with strikethrough when done).
/// Clicking the reminder text opens the edit dialog; the checkbox toggles completion.
fn reminder_row<'a>(
    reminder: &'a Reminder,
    calendar: Option<&'a CalendarAccount>,
    show_calendar_name: bool,
    use_24h_time: bool,
) -> Element<'a, Message> {
    let is_done = reminder.completed;
    let id = reminder.id;

    let check = checkbox(is_done)
        .size(18)
        .on_toggle(move |checked| Message::ToggleReminder {
            id,
            completed: checked,
        });

    let title_widget = rich_text([span::<(), _>(reminder.title.as_str()).strikethrough(is_done)])
        .size(14)
        .class(cosmic::theme::Text::Custom(if is_done {
            done_text
        } else {
            normal_text
        }));

    let mut label_col = column::with_capacity(2)
        .spacing(2)
        .width(Length::Fill)
        .push(title_widget);

    let mut sub_bits = Vec::new();
    if let Some(time) = reminder.due_time {
        sub_bits.push(format!("Due {}", format_time(time, use_24h_time)));
    }
    if show_calendar_name
        && let Some(cal) = calendar
    {
        sub_bits.push(cal.name.clone());
    }
    if !sub_bits.is_empty() {
        label_col = label_col.push(
            text::caption(sub_bits.join(" • ")).class(cosmic::theme::Text::Custom(if is_done {
                done_text
            } else {
                muted_text
            })),
        );
    }

    let clickable_label = button::custom(label_col)
        .on_press(Message::OpenEditReminder(id))
        .width(Length::Fill)
        .padding(0)
        .class(transparent_row_button());

    let actions = row::with_capacity(2)
        .spacing(2)
        .align_y(Alignment::Center)
        .push(
            button::icon(icon::from_name("document-edit-symbolic"))
                .extra_small()
                .on_press(Message::OpenEditReminder(id))
                .tooltip("Edit reminder"),
        )
        .push(
            button::icon(icon::from_name("user-trash-symbolic"))
                .extra_small()
                .on_press(Message::DeleteReminder(id))
                .tooltip("Delete reminder"),
        );

    let row_content = row::with_capacity(3)
        .spacing(12)
        .align_y(Alignment::Center)
        .push(check)
        .push(clickable_label)
        .push(actions);

    container(row_content)
        .padding([10, 12])
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(item_card_style))
        .into()
}

fn transparent_row_button() -> cosmic::theme::Button {
    let style_fn = |theme: &cosmic::Theme, hovered: bool| {
        let on_bg = Color::from(theme.cosmic().on_bg_color());
        button::Style {
            background: if hovered {
                Some(Background::Color(with_alpha(on_bg, 0.04)))
            } else {
                None
            },
            border_radius: Radius::from(8.0),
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

fn search_event_row<'a>(event: &'a Event, use_24h_time: bool) -> Element<'a, Message> {
    let accent = tag_color(event.tag);
    let when = format!(
        "{} • {}",
        event.date.format("%b %-d, %Y"),
        format_time(event.start_time, use_24h_time)
    );
    let content = row::with_capacity(2)
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            container(widget::space().width(4.0).height(28.0)).class(
                cosmic::theme::Container::custom(move |_| {
                    cosmic::iced::widget::container::Style {
                        background: Some(Background::Color(accent)),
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
        .push(
            column::with_capacity(2)
                .spacing(2)
                .width(Length::Fill)
                .push(text::heading(&event.title))
                .push(text::caption(when).class(cosmic::theme::Text::Custom(muted_text))),
        );

    container(
        button::custom(content)
            .on_press(Message::JumpToEvent {
                date: event.date,
                id: event.id,
            })
            .width(Length::Fill)
            .padding(0)
            .class(transparent_row_button()),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .class(cosmic::theme::Container::custom(item_card_style))
    .into()
}

fn search_reminder_row<'a>(reminder: &'a Reminder, use_24h_time: bool) -> Element<'a, Message> {
    let when = match reminder.due_time {
        Some(t) => format!(
            "{} • Due {}",
            reminder.due_date.format("%b %-d, %Y"),
            format_time(t, use_24h_time)
        ),
        None => reminder.due_date.format("%b %-d, %Y").to_string(),
    };

    let title = rich_text([span::<(), _>(reminder.title.as_str()).strikethrough(reminder.completed)])
        .size(14)
        .class(cosmic::theme::Text::Custom(if reminder.completed {
            done_text
        } else {
            normal_text
        }));

    let content = column::with_capacity(2)
        .spacing(2)
        .width(Length::Fill)
        .push(title)
        .push(text::caption(when).class(cosmic::theme::Text::Custom(muted_text)));

    container(
        button::custom(content)
            .on_press(Message::JumpToReminder {
                date: reminder.due_date,
                id: reminder.id,
            })
            .width(Length::Fill)
            .padding(0)
            .class(transparent_row_button()),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .class(cosmic::theme::Container::custom(item_card_style))
    .into()
}

fn item_card_style(theme: &cosmic::Theme) -> cosmic::iced::widget::container::Style {
    let cosmic = theme.cosmic();
    let on_bg = Color::from(cosmic.on_bg_color());
    let bg = if cosmic.is_dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.04)
    } else {
        Color::from_rgba(0.0, 0.0, 0.0, 0.028)
    };
    cosmic::iced::widget::container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            radius: Radius::from(10.0),
            width: 1.0,
            color: with_alpha(on_bg, 0.08),
        },
        ..Default::default()
    }
}

fn normal_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(Color::from(theme.cosmic().on_bg_color())),
        ..Default::default()
    }
}

fn done_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.45)),
        ..Default::default()
    }
}

fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.62)),
        ..Default::default()
    }
}

fn muted_svg(theme: &cosmic::Theme) -> cosmic::iced::widget::svg::Style {
    cosmic::iced::widget::svg::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.35)),
    }
}
