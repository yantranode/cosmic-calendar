//! Modal Settings dialog for theme, calendar accounts, notifications, alarms, and display.
//!
//! Uses native `libcosmic` `Dialog`, `toggler`, `dropdown`, and `scrollable` widgets
//! so it adapts immediately when switching between System, Light, and Dark themes.
//! Every change persists locally to SQLite (`~/.local/share/chronocosmic/calendar.db`).

use crate::app::Message;
use crate::db::{
    ACCOUNT_COLORS, AlarmSound, AppSettings, CalendarAccount, Database, LEAD_TIME_OPTIONS,
    ThemePreference,
};
use crate::views::{hex_color, with_alpha};
use cosmic::Element;
use cosmic::iced::border::Radius;
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, button, column, container, dialog, dropdown, icon, row, scrollable, text, text_input, toggler};

/// Holds the inline form fields when adding or editing a local calendar account in Settings.
#[derive(Debug, Clone)]
pub struct AccountFormState {
    pub editing_id: Option<i64>,
    pub name: String,
    pub email: String,
    pub color_hex: String,
    pub error: Option<String>,
}

impl AccountFormState {
    pub fn new_account() -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            email: String::new(),
            color_hex: ACCOUNT_COLORS[2].1.to_string(), // Emerald default for new accounts
            error: None,
        }
    }

    pub fn from_account(account: &CalendarAccount) -> Self {
        Self {
            editing_id: Some(account.id),
            name: account.name.clone(),
            email: account.email.clone().unwrap_or_default(),
            color_hex: account.color_hex.clone(),
            error: None,
        }
    }
}

/// Builds the native COSMIC Settings dialog.
pub fn view<'a>(
    settings: &'a AppSettings,
    calendars: &'a [CalendarAccount],
    account_form: Option<&'a AccountFormState>,
    test_feedback: Option<&'a str>,
    export_feedback: Option<&'a str>,
) -> Element<'a, Message> {
    // 1. Appearance / Theme section
    let mut theme_buttons = row::with_capacity(ThemePreference::ALL.len()).spacing(8);
    for pref in ThemePreference::ALL {
        let is_selected = settings.theme == pref;
        let btn = if is_selected {
            button::suggested(pref.label())
                .on_press(Message::ThemeChanged(pref))
                .width(Length::Fill)
                .padding([7, 14])
        } else {
            button::standard(pref.label())
                .on_press(Message::ThemeChanged(pref))
                .width(Length::Fill)
                .padding([7, 14])
        };
        theme_buttons = theme_buttons.push(btn);
    }

    let appearance_section = column::with_capacity(2)
        .spacing(10)
        .width(Length::Fill)
        .push(section_heading("APPEARANCE"))
        .push(
            column::with_capacity(2)
                .spacing(6)
                .push(
                    text::caption("Choose your preferred app theme (System follows Pop!_OS COSMIC and its accent color).")
                        .class(cosmic::theme::Text::Custom(muted_text)),
                )
                .push(theme_buttons),
        );

    // 2. Calendar Accounts section
    let mut accounts_header = row::with_capacity(2)
        .align_y(Alignment::Center)
        .spacing(8)
        .push(section_heading("CALENDAR ACCOUNTS"))
        .push(widget::space::horizontal());
    if account_form.is_none() {
        accounts_header = accounts_header.push(
            button::standard("+ Add Account")
                .on_press(Message::OpenAddAccount)
                .padding([5, 12]),
        );
    }

    let mut accounts_list = column::with_capacity(calendars.len() + 2).spacing(8);
    let can_delete = calendars.len() > 1;
    for cal in calendars {
        accounts_list = accounts_list.push(account_row(cal, can_delete));
    }

    if let Some(form) = account_form {
        accounts_list = accounts_list.push(account_editor_card(form));
    }

    let accounts_section = column::with_capacity(3)
        .spacing(10)
        .width(Length::Fill)
        .push(accounts_header)
        .push(accounts_list)
        .push(
            text::caption("Local accounts are stored offline in SQLite. Toggle visibility to filter your calendar view.")
                .class(cosmic::theme::Text::Custom(muted_text)),
        );

    // 3. Notifications & Alarm section
    let lead_labels: Vec<&'static str> = LEAD_TIME_OPTIONS.iter().map(|(_, l)| *l).collect();
    let selected_lead = LEAD_TIME_OPTIONS
        .iter()
        .position(|(m, _)| *m == settings.event_lead_minutes)
        .or(Some(2));

    let sound_labels: Vec<&'static str> = AlarmSound::ALL.iter().map(|s| s.label()).collect();
    let selected_sound = AlarmSound::ALL
        .iter()
        .position(|s| *s == settings.alarm_sound)
        .or(Some(0));

    let notifications_section = column::with_capacity(7)
        .spacing(12)
        .width(Length::Fill)
        .push(section_heading("NOTIFICATIONS & ALARM"))
        .push(toggle_row(
            "Event desktop notifications",
            "Early heads-up before events plus an alarm right at start time",
            settings.notifications_enabled,
            Message::ToggleNotificationsEnabled,
        ))
        .push(
            row::with_capacity(2)
                .spacing(12)
                .align_y(Alignment::Center)
                .push(setting_label(
                    "Notify before events",
                    "How early to alert you prior to start time",
                ))
                .push(
                    dropdown(lead_labels, selected_lead, |idx| {
                        let mins = LEAD_TIME_OPTIONS[idx].0;
                        Message::EventLeadTimeChanged(mins)
                    })
                    .width(Length::Fixed(185.0)),
                ),
        )
        .push(toggle_row(
            "Reminder notifications",
            "Notify when a timed reminder reaches its due time",
            settings.reminder_notifications,
            Message::ToggleReminderNotifications,
        ))
        .push(toggle_row(
            "Play alarm sound",
            "Play an audio alert alongside notifications via PipeWire",
            settings.alarm_sound_enabled,
            Message::ToggleAlarmSoundEnabled,
        ))
        .push(
            row::with_capacity(3)
                .spacing(8)
                .align_y(Alignment::Center)
                .push(setting_label(
                    "Alarm sound",
                    "Sound played for event and reminder alerts",
                ))
                .push(
                    dropdown(sound_labels, selected_sound, |idx| {
                        Message::AlarmSoundChanged(AlarmSound::ALL[idx])
                    })
                    .width(Length::Fixed(140.0)),
                )
                .push(
                    button::standard("Preview")
                        .on_press(Message::PreviewAlarmSound)
                        .padding([6, 12]),
                ),
        )
        .push(toggle_row(
            "Persistent critical alarm",
            "Keep notifications on screen until you dismiss them",
            settings.urgent_alarm,
            Message::ToggleUrgentAlarm,
        ));

    let mut test_row = row::with_capacity(2)
        .spacing(12)
        .align_y(Alignment::Center)
        .push(
            button::standard("Test Notification & Alarm")
                .on_press(Message::TestNotification)
                .padding([7, 14]),
        );
    if let Some(feedback) = test_feedback {
        test_row = test_row.push(text::caption(feedback).class(cosmic::theme::Text::Accent));
    }

    // 4. Display section
    let display_section = column::with_capacity(3)
        .spacing(12)
        .width(Length::Fill)
        .push(section_heading("DISPLAY"))
        .push(toggle_row(
            "24-hour time format",
            "Show 14:30 instead of 2:30 PM",
            settings.use_24h_time,
            Message::Toggle24hTime,
        ))
        .push(toggle_row(
            "Start week on Monday",
            "Show Mon–Sun columns instead of Sun–Sat",
            settings.week_starts_monday,
            Message::ToggleWeekStartsMonday,
        ));

    let mut export_row = row::with_capacity(2)
        .spacing(12)
        .align_y(Alignment::Center)
        .push(
            button::standard("Export .ics Backup")
                .on_press(Message::ExportIcs)
                .padding([7, 14]),
        );
    if let Some(feedback) = export_feedback {
        export_row = export_row.push(text::caption(feedback).class(cosmic::theme::Text::Accent));
    }

    let db_path = Database::default_db_path();
    let footer_note = column::with_capacity(3)
        .spacing(4)
        .push(
            text::caption(
                "Notifications and alarms fire while ChronoCOSMIC is running (open or minimized). Shortcuts: Ctrl+N new, Ctrl+T today, Ctrl+, settings.",
            )
            .class(cosmic::theme::Text::Custom(muted_text)),
        )
        .push(
            text::caption(format!("Local database: {}", db_path.display()))
                .class(cosmic::theme::Text::Custom(muted_text)),
        )
        .push(
            text::caption(format!("ChronoCOSMIC v{}", env!("CARGO_PKG_VERSION")))
                .class(cosmic::theme::Text::Custom(muted_text)),
        );

    let inner = column::with_capacity(11)
        .spacing(16)
        .width(Length::Fill)
        .push(appearance_section)
        .push(widget::divider::horizontal::light())
        .push(accounts_section)
        .push(widget::divider::horizontal::light())
        .push(notifications_section)
        .push(test_row)
        .push(widget::divider::horizontal::light())
        .push(display_section)
        .push(widget::divider::horizontal::light())
        .push(export_row)
        .push(footer_note);

    let body = container(scrollable(container(inner).padding([0, 6])))
        .max_height(490.0)
        .width(Length::Fill);

    dialog()
        .title("Settings")
        .width(Length::Fixed(580.0))
        .control(body)
        .primary_action(button::suggested("Done").on_press(Message::CloseSettings))
        .into()
}

fn account_row<'a>(cal: &'a CalendarAccount, can_delete: bool) -> Element<'a, Message> {
    let color = hex_color(&cal.color_hex);
    let cal_id = cal.id;

    let mut label = column::with_capacity(2).spacing(1).width(Length::Fill);
    label = label.push(text::body(&cal.name));
    if let Some(ref email) = cal.email
        && !email.trim().is_empty()
    {
        label = label.push(
            text::caption(email.trim()).class(cosmic::theme::Text::Custom(muted_text)),
        );
    }

    let mut delete_btn = button::icon(icon::from_name("user-trash-symbolic"))
        .extra_small()
        .tooltip(if can_delete {
            "Delete account (items move to another calendar)"
        } else {
            "Keep at least one calendar account"
        });
    if can_delete {
        delete_btn = delete_btn.on_press(Message::DeleteAccount(cal_id));
    }

    let content = row::with_capacity(5)
        .spacing(10)
        .align_y(Alignment::Center)
        .push(
            container(widget::space().width(11.0).height(11.0)).class(
                cosmic::theme::Container::custom(move |_| {
                    cosmic::iced::widget::container::Style {
                        background: Some(Background::Color(color)),
                        border: Border {
                            radius: Radius::from(6.0),
                            width: 0.0,
                            color: Color::TRANSPARENT,
                        },
                        ..Default::default()
                    }
                }),
            ),
        )
        .push(label)
        .push(
            toggler(cal.visible).on_toggle(move |visible| Message::ToggleCalendarVisible {
                id: cal_id,
                visible,
            }),
        )
        .push(
            button::icon(icon::from_name("document-edit-symbolic"))
                .extra_small()
                .on_press(Message::OpenEditAccount(cal_id))
                .tooltip("Edit account"),
        )
        .push(delete_btn);

    container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(soft_card_style))
        .into()
}

fn account_editor_card<'a>(form: &'a AccountFormState) -> Element<'a, Message> {
    let is_editing = form.editing_id.is_some();

    let mut colors_row = row::with_capacity(ACCOUNT_COLORS.len()).spacing(8);
    for (name, hex) in ACCOUNT_COLORS {
        let color = hex_color(hex);
        let selected = form.color_hex.eq_ignore_ascii_case(hex);
        let hex_owned = hex.to_string();
        let swatch = button::custom(widget::space().width(18.0).height(18.0))
            .on_press(Message::AccountColorChanged(hex_owned))
            .padding(3)
            .class(color_swatch_button(color, selected));
        colors_row = colors_row.push(widget::tooltip(
            swatch,
            text::caption(name),
            cosmic::iced::widget::tooltip::Position::Top,
        ));
    }

    let mut col = column::with_capacity(5)
        .spacing(10)
        .width(Length::Fill)
        .push(text::caption_heading(if is_editing {
            "Edit Calendar Account"
        } else {
            "New Calendar Account"
        }))
        .push(
            row::with_capacity(2)
                .spacing(8)
                .push(
                    text_input("Account name (e.g. Work)", &form.name)
                        .on_input(Message::AccountNameChanged)
                        .on_submit(|_| Message::SaveAccount),
                )
                .push(
                    text_input("Label / email (optional)", &form.email)
                        .on_input(Message::AccountEmailChanged)
                        .on_submit(|_| Message::SaveAccount),
                ),
        )
        .push(
            row::with_capacity(2)
                .spacing(10)
                .align_y(Alignment::Center)
                .push(text::caption("Color").class(cosmic::theme::Text::Custom(muted_text)))
                .push(colors_row),
        );

    if let Some(ref err) = form.error {
        col = col.push(text::caption(err).class(cosmic::theme::Text::Custom(error_text)));
    }

    col = col.push(
        row::with_capacity(3)
            .spacing(8)
            .push(widget::space::horizontal())
            .push(
                button::standard("Cancel")
                    .on_press(Message::CancelAccountForm)
                    .padding([5, 12]),
            )
            .push(
                button::suggested(if is_editing { "Save" } else { "Add" })
                    .on_press(Message::SaveAccount)
                    .padding([5, 14]),
            ),
    );

    container(col)
        .padding(12)
        .width(Length::Fill)
        .class(cosmic::theme::Container::custom(soft_card_style))
        .into()
}

fn color_swatch_button(color: Color, selected: bool) -> cosmic::theme::Button {
    let style_fn = move |theme: &cosmic::Theme| {
        let on_bg = Color::from(theme.cosmic().on_bg_color());
        button::Style {
            background: Some(Background::Color(color)),
            border_radius: Radius::from(999.0),
            border_width: if selected { 2.5 } else { 1.0 },
            border_color: if selected {
                on_bg
            } else {
                with_alpha(on_bg, 0.25)
            },
            ..button::Style::new()
        }
    };
    cosmic::theme::Button::Custom {
        active: Box::new(move |_, theme| style_fn(theme)),
        disabled: Box::new(move |theme| style_fn(theme)),
        hovered: Box::new(move |_, theme| style_fn(theme)),
        pressed: Box::new(move |_, theme| style_fn(theme)),
    }
}

fn soft_card_style(theme: &cosmic::Theme) -> cosmic::iced::widget::container::Style {
    let on_bg = Color::from(theme.cosmic().on_bg_color());
    cosmic::iced::widget::container::Style {
        background: Some(Background::Color(with_alpha(on_bg, 0.04))),
        border: Border {
            radius: Radius::from(10.0),
            width: 1.0,
            color: with_alpha(on_bg, 0.09),
        },
        ..Default::default()
    }
}

fn section_heading<'a>(label: &'static str) -> Element<'a, Message> {
    text::caption_heading(label)
        .class(cosmic::theme::Text::Custom(muted_text))
        .into()
}

fn setting_label<'a>(title: &'static str, subtitle: &'static str) -> Element<'a, Message> {
    column::with_capacity(2)
        .spacing(2)
        .width(Length::Fill)
        .push(text::body(title))
        .push(text::caption(subtitle).class(cosmic::theme::Text::Custom(muted_text)))
        .into()
}

fn toggle_row<'a>(
    title: &'static str,
    subtitle: &'static str,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row::with_capacity(2)
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(setting_label(title, subtitle))
        .push(toggler(value).on_toggle(on_toggle))
        .into()
}

fn muted_text(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(with_alpha(Color::from(theme.cosmic().on_bg_color()), 0.62)),
        ..Default::default()
    }
}

fn error_text(_theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgb(0.90, 0.30, 0.28)),
        ..Default::default()
    }
}
