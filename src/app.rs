//! Main application state, message routing, and COSMIC `Application` implementation.
//!
//! ChronoCOSMIC follows the Model-View-Update (Elm) pattern used by `libcosmic`:
//! - **Model**: `ChronoApp` holds the database handle, active month/day, cached rows,
//!   and optional modal editor state.
//! - **Message**: Every user click, keystroke, or background timer tick sends a `Message`.
//! - **Update**: `update()` mutates state, persists changes to SQLite, and refreshes views.
//! - **View**: `view()` composes the two-pane layout from `views::month` and `views::agenda`.

use crate::db::{
    AlarmSound, AppSettings, CalendarAccount, Database, DaySummary, Event, EventTag,
    NewCalendarAccount, Reminder, ThemePreference,
};
use crate::notifications;
use crate::views::editor::{EditorState, ItemKind};
use crate::views::settings::AccountFormState;
use crate::views::{self, month};
use chrono::{Datelike, Local, NaiveDate};
use cosmic::app::{Core, Task};
use cosmic::iced::keyboard::{self, Key};
use cosmic::iced::{Event as IcedEvent, Length, Subscription, event};
use cosmic::widget::{button, container, icon, row};
use cosmic::{Application, ApplicationExt, Element};
use std::collections::HashMap;
use std::time::Duration;

/// Unique desktop ID matching `data/com.local.ChronoCOSMIC.desktop`.
pub const APP_ID: &str = "com.local.ChronoCOSMIC";

/// All events that can happen in the app (UI interactions + background timer ticks).
#[derive(Debug, Clone)]
pub enum Message {
    // Calendar navigation
    PrevMonth,
    NextMonth,
    GoToday,
    SelectDate(NaiveDate),

    // Global search across all dates
    SearchQueryChanged(String),
    ClearSearch,
    JumpToEvent { date: NaiveDate, id: i64 },
    JumpToReminder { date: NaiveDate, id: i64 },

    // Viewing saved event details & opening the create / edit dialog
    OpenEventDetail(i64),
    CloseEventDetail,
    OpenCreateDialog,
    OpenEditEvent(i64),
    OpenEditReminder(i64),
    CloseEditor,

    // Editor form field updates
    EditorKindChanged(ItemKind),
    EditorCalendarChanged(i64),
    EditorTitleChanged(String),
    EditorDateChanged(String),
    EditorStartTimeChanged(String),
    EditorEndTimeChanged(String),
    EditorNotesChanged(String),
    EditorTagChanged(EventTag),
    EditorNotifyToggled(bool),

    // Database mutations
    SaveEditor,
    DeleteFromEditor,
    DeleteEvent(i64),
    DeleteReminder(i64),
    ToggleReminder { id: i64, completed: bool },

    // Settings dialog, theme, and calendar account management
    OpenSettings,
    CloseSettings,
    ThemeChanged(ThemePreference),
    ToggleCalendarVisible { id: i64, visible: bool },
    OpenAddAccount,
    OpenEditAccount(i64),
    CancelAccountForm,
    AccountNameChanged(String),
    AccountEmailChanged(String),
    AccountColorChanged(String),
    SaveAccount,
    DeleteAccount(i64),
    ToggleNotificationsEnabled(bool),
    EventLeadTimeChanged(i64),
    ToggleReminderNotifications(bool),
    ToggleAlarmSoundEnabled(bool),
    AlarmSoundChanged(AlarmSound),
    PreviewAlarmSound,
    ToggleUrgentAlarm(bool),
    Toggle24hTime(bool),
    ToggleWeekStartsMonday(bool),
    TestNotification,
    ExportIcs,

    // Periodic 5-second timer for accurate desktop notifications, alarms & midnight rollover
    NotificationTick,
}

/// Top-level application struct managed by `libcosmic`.
pub struct ChronoApp {
    core: Core,
    db: Database,
    settings: AppSettings,
    calendars: Vec<CalendarAccount>,
    show_settings: bool,
    account_form: Option<AccountFormState>,
    test_feedback: Option<String>,
    export_feedback: Option<String>,
    search_query: String,
    search_events: Vec<Event>,
    search_reminders: Vec<Reminder>,
    today: NaiveDate,
    displayed_year: i32,
    displayed_month: u32,
    selected_date: NaiveDate,
    month_summaries: HashMap<NaiveDate, DaySummary>,
    day_events: Vec<Event>,
    day_reminders: Vec<Reminder>,
    detail_event_id: Option<i64>,
    editor: Option<EditorState>,
}

impl ChronoApp {
    /// Returns the preferred calendar account ID for newly created items.
    fn default_calendar_id(&self) -> i64 {
        self.calendars
            .iter()
            .find(|c| c.visible)
            .or_else(|| self.calendars.first())
            .map(|c| c.id)
            .unwrap_or(1)
    }

    /// Reloads accounts, month grid dots, and the selected day's agenda from SQLite.
    fn reload_data(&mut self) {
        self.calendars = self.db.calendars().unwrap_or_else(|err| {
            eprintln!("Failed to load calendar accounts: {err}");
            Vec::new()
        });

        let (start, end) = month::month_grid_bounds(
            self.displayed_year,
            self.displayed_month,
            self.settings.week_starts_monday,
        );

        self.month_summaries = self
            .db
            .summaries_in_range(start, end)
            .unwrap_or_else(|err| {
                eprintln!("Failed to load month summaries: {err}");
                HashMap::new()
            });

        self.day_events = self
            .db
            .events_for_date(self.selected_date)
            .unwrap_or_else(|err| {
                eprintln!("Failed to load events: {err}");
                Vec::new()
            });

        self.day_reminders = self
            .db
            .reminders_for_date(self.selected_date)
            .unwrap_or_else(|err| {
                eprintln!("Failed to load reminders: {err}");
                Vec::new()
            });

        self.refresh_search();
    }

    /// Re-runs cross-date search when the search query is non-empty.
    fn refresh_search(&mut self) {
        if self.search_query.trim().is_empty() {
            self.search_events.clear();
            self.search_reminders.clear();
            return;
        }
        self.search_events = self
            .db
            .search_events(&self.search_query)
            .unwrap_or_default();
        self.search_reminders = self
            .db
            .search_reminders(&self.search_query)
            .unwrap_or_default();
    }

    /// Runs the upcoming-event / due-reminder check right now. Returns how many alerts fired.
    fn run_notification_check(&self) -> usize {
        let now = Local::now().naive_local();
        match notifications::check_and_notify(&self.db, now, &self.settings) {
            Ok(sent) => sent,
            Err(err) => {
                eprintln!("Notification check failed: {err}");
                0
            }
        }
    }

    /// Persists the current `AppSettings` to SQLite.
    fn persist_settings(&self) {
        if let Err(err) = self.db.save_settings(&self.settings) {
            eprintln!("Failed to save settings: {err}");
        }
    }
}

impl Application for ChronoApp {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        let db = Database::open_default()
            .expect("Failed to open local SQLite database at ~/.local/share/chronocosmic/calendar.db");

        let settings = db.load_settings().unwrap_or_else(|err| {
            eprintln!("Failed to load settings, using defaults: {err}");
            AppSettings::default()
        });
        let today = Local::now().date_naive();

        let mut app = Self {
            core,
            db,
            settings,
            calendars: Vec::new(),
            show_settings: false,
            account_form: None,
            test_feedback: None,
            export_feedback: None,
            search_query: String::new(),
            search_events: Vec::new(),
            search_reminders: Vec::new(),
            today,
            displayed_year: today.year(),
            displayed_month: today.month(),
            selected_date: today,
            month_summaries: HashMap::new(),
            day_events: Vec::new(),
            day_reminders: Vec::new(),
            detail_event_id: None,
            editor: None,
        };

        app.reload_data();
        app.run_notification_check();
        app.set_header_title("ChronoCOSMIC".to_string());

        let title_task = if let Some(id) = app.core.main_window_id() {
            app.set_window_title("ChronoCOSMIC".to_string(), id)
        } else {
            Task::none()
        };
        let theme_task = apply_theme_task(app.settings.theme);
        (app, Task::batch([title_task, theme_task]))
    }

    /// Places a clean Settings gear button on the right side of the COSMIC header bar.
    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        vec![
            button::icon(icon::from_name("preferences-system-symbolic"))
                .on_press(Message::OpenSettings)
                .tooltip("Settings")
                .into(),
        ]
    }

    /// Displays the active modal dialog (editor, event detail view, or Settings).
    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        if let Some(ref editor) = self.editor {
            Some(views::editor::view(editor, &self.calendars))
        } else if let Some(id) = self.detail_event_id
            && let Some(event) = self.day_events.iter().find(|e| e.id == id)
        {
            let cal = self.calendars.iter().find(|c| c.id == event.calendar_id);
            Some(views::detail::view(event, cal, &self.settings))
        } else if self.show_settings {
            Some(views::settings::view(
                &self.settings,
                &self.calendars,
                self.account_form.as_ref(),
                self.test_feedback.as_deref(),
                self.export_feedback.as_deref(),
            ))
        } else {
            None
        }
    }

    /// Closes whichever dialog is open (or clears active search) on Escape.
    fn on_escape(&mut self) -> Task<Self::Message> {
        if self.editor.is_some() {
            self.editor = None;
        } else if self.detail_event_id.is_some() {
            self.detail_event_id = None;
        } else if self.account_form.is_some() {
            self.account_form = None;
        } else if self.show_settings {
            self.show_settings = false;
            self.test_feedback = None;
            self.export_feedback = None;
        } else if !self.search_query.is_empty() {
            self.search_query.clear();
            self.refresh_search();
        }
        Task::none()
    }

    /// Fires a `NotificationTick` every 5 seconds for crisp on-time alarms,
    /// plus listens for global shortcuts (`Ctrl+N`, `Ctrl+T`, `Ctrl+,`).
    fn subscription(&self) -> Subscription<Self::Message> {
        let timer =
            cosmic::iced::time::every(Duration::from_secs(5)).map(|_| Message::NotificationTick);

        let shortcuts = event::listen_with(|evt, _status, _id| match evt {
            IcedEvent::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if modifiers.control() && !modifiers.alt() =>
            {
                match key.as_ref() {
                    Key::Character("n") | Key::Character("N") => Some(Message::OpenCreateDialog),
                    Key::Character("t") | Key::Character("T") => Some(Message::GoToday),
                    Key::Character(",") => Some(Message::OpenSettings),
                    _ => None,
                }
            }
            _ => None,
        });

        Subscription::batch([timer, shortcuts])
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::PrevMonth => {
                if self.displayed_month == 1 {
                    self.displayed_month = 12;
                    self.displayed_year -= 1;
                } else {
                    self.displayed_month -= 1;
                }
                self.reload_data();
            }
            Message::NextMonth => {
                if self.displayed_month == 12 {
                    self.displayed_month = 1;
                    self.displayed_year += 1;
                } else {
                    self.displayed_month += 1;
                }
                self.reload_data();
            }
            Message::GoToday => {
                self.today = Local::now().date_naive();
                self.displayed_year = self.today.year();
                self.displayed_month = self.today.month();
                self.selected_date = self.today;
                self.reload_data();
            }
            Message::SelectDate(date) => {
                self.selected_date = date;
                self.displayed_year = date.year();
                self.displayed_month = date.month();
                self.reload_data();
            }

            Message::SearchQueryChanged(query) => {
                self.search_query = query;
                self.refresh_search();
            }
            Message::ClearSearch => {
                self.search_query.clear();
                self.refresh_search();
            }
            Message::JumpToEvent { date, id } => {
                self.selected_date = date;
                self.displayed_year = date.year();
                self.displayed_month = date.month();
                self.reload_data();
                self.detail_event_id = Some(id);
            }
            Message::JumpToReminder { date, id } => {
                self.selected_date = date;
                self.displayed_year = date.year();
                self.displayed_month = date.month();
                self.reload_data();
                if let Some(reminder) = self.day_reminders.iter().find(|r| r.id == id) {
                    self.editor = Some(EditorState::from_reminder(reminder));
                }
            }
            Message::OpenEventDetail(id) => {
                self.editor = None;
                self.show_settings = false;
                self.detail_event_id = Some(id);
            }
            Message::CloseEventDetail => {
                self.detail_event_id = None;
            }
            Message::OpenCreateDialog => {
                self.detail_event_id = None;
                self.editor = Some(EditorState::new_item(
                    self.selected_date,
                    self.default_calendar_id(),
                ));
            }
            Message::OpenEditEvent(id) => {
                if let Some(event) = self.day_events.iter().find(|e| e.id == id) {
                    self.detail_event_id = None;
                    self.editor = Some(EditorState::from_event(event));
                }
            }
            Message::OpenEditReminder(id) => {
                if let Some(reminder) = self.day_reminders.iter().find(|r| r.id == id) {
                    self.detail_event_id = None;
                    self.editor = Some(EditorState::from_reminder(reminder));
                }
            }
            Message::CloseEditor => {
                self.editor = None;
            }

            Message::EditorKindChanged(kind) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.kind = kind;
                    editor.error = None;
                    if kind == ItemKind::Reminder {
                        // Reminders allow an optional time; default blank when switching.
                        editor.start_time_text.clear();
                    } else if editor.start_time_text.is_empty() {
                        editor.start_time_text = "09:00".to_string();
                    }
                }
            }
            Message::EditorCalendarChanged(calendar_id) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.calendar_id = calendar_id;
                }
            }
            Message::EditorTitleChanged(value) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.title = value;
                    editor.error = None;
                }
            }
            Message::EditorDateChanged(value) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.date_text = value;
                    editor.error = None;
                }
            }
            Message::EditorStartTimeChanged(value) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.start_time_text = value;
                    editor.error = None;
                }
            }
            Message::EditorEndTimeChanged(value) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.end_time_text = value;
                    editor.error = None;
                }
            }
            Message::EditorNotesChanged(value) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.location_notes = value;
                }
            }
            Message::EditorTagChanged(tag) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.tag = tag;
                }
            }
            Message::EditorNotifyToggled(enabled) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.notify_enabled = enabled;
                }
            }

            Message::SaveEditor => {
                let Some(editor) = self.editor.clone() else {
                    return Task::none();
                };
                let now = Local::now().naive_local();
                let lead_minutes = self.settings.event_lead_minutes;

                let result = match editor.kind {
                    ItemKind::Event => editor.validate_event().and_then(|new_event| {
                        let target_date = new_event.date;
                        match editor.editing_id {
                            Some(id) => self.db.update_event(id, &new_event, now, lead_minutes),
                            None => self.db.add_event(&new_event, now, lead_minutes).map(|_| ()),
                        }
                        .map(|_| target_date)
                    }),
                    ItemKind::Reminder => editor.validate_reminder().and_then(|new_reminder| {
                        let target_date = new_reminder.due_date;
                        match editor.editing_id {
                            Some(id) => self.db.update_reminder(id, &new_reminder),
                            None => self.db.add_reminder(&new_reminder).map(|_| ()),
                        }
                        .map(|_| target_date)
                    }),
                };

                match result {
                    Ok(target_date) => {
                        self.editor = None;
                        self.selected_date = target_date;
                        self.displayed_year = target_date.year();
                        self.displayed_month = target_date.month();
                        self.reload_data();
                        // Do NOT fire an immediate notification on Save; the 5-second background
                        // timer will trigger alerts precisely when the scheduled time arrives.
                    }
                    Err(err_msg) => {
                        if let Some(active) = self.editor.as_mut() {
                            active.error = Some(err_msg);
                        }
                    }
                }
            }

            Message::DeleteFromEditor => {
                if let Some(editor) = self.editor.take()
                    && let Some(id) = editor.editing_id
                {
                    let res = match editor.kind {
                        ItemKind::Event => self.db.delete_event(id),
                        ItemKind::Reminder => self.db.delete_reminder(id),
                    };
                    if let Err(err) = res {
                        eprintln!("Failed to delete item: {err}");
                    }
                    self.reload_data();
                }
            }
            Message::DeleteEvent(id) => {
                if self.detail_event_id == Some(id) {
                    self.detail_event_id = None;
                }
                if let Err(err) = self.db.delete_event(id) {
                    eprintln!("Failed to delete event: {err}");
                }
                self.reload_data();
            }
            Message::DeleteReminder(id) => {
                if let Err(err) = self.db.delete_reminder(id) {
                    eprintln!("Failed to delete reminder: {err}");
                }
                self.reload_data();
            }
            Message::ToggleReminder { id, completed } => {
                if let Err(err) = self.db.set_reminder_completed(id, completed) {
                    eprintln!("Failed to toggle reminder: {err}");
                }
                self.reload_data();
            }

            Message::OpenSettings => {
                self.editor = None;
                self.detail_event_id = None;
                self.account_form = None;
                self.test_feedback = None;
                self.export_feedback = None;
                self.show_settings = true;
            }
            Message::CloseSettings => {
                self.show_settings = false;
                self.account_form = None;
                self.test_feedback = None;
                self.export_feedback = None;
            }
            Message::ThemeChanged(pref) => {
                self.settings.theme = pref;
                self.persist_settings();
                return apply_theme_task(pref);
            }
            Message::ToggleCalendarVisible { id, visible } => {
                if let Err(err) = self.db.set_calendar_visible(id, visible) {
                    eprintln!("Failed to toggle calendar visibility: {err}");
                }
                self.reload_data();
            }
            Message::OpenAddAccount => {
                self.account_form = Some(AccountFormState::new_account());
            }
            Message::OpenEditAccount(id) => {
                if let Some(cal) = self.calendars.iter().find(|c| c.id == id) {
                    self.account_form = Some(AccountFormState::from_account(cal));
                }
            }
            Message::CancelAccountForm => {
                self.account_form = None;
            }
            Message::AccountNameChanged(value) => {
                if let Some(form) = self.account_form.as_mut() {
                    form.name = value;
                    form.error = None;
                }
            }
            Message::AccountEmailChanged(value) => {
                if let Some(form) = self.account_form.as_mut() {
                    form.email = value;
                }
            }
            Message::AccountColorChanged(hex) => {
                if let Some(form) = self.account_form.as_mut() {
                    form.color_hex = hex;
                }
            }
            Message::SaveAccount => {
                let Some(form) = self.account_form.clone() else {
                    return Task::none();
                };
                let payload = NewCalendarAccount {
                    name: form.name,
                    email: if form.email.trim().is_empty() {
                        None
                    } else {
                        Some(form.email)
                    },
                    color_hex: form.color_hex,
                };
                let res = match form.editing_id {
                    Some(id) => self.db.update_calendar(id, &payload),
                    None => self.db.add_calendar(&payload).map(|_| ()),
                };
                match res {
                    Ok(()) => {
                        self.account_form = None;
                        self.reload_data();
                    }
                    Err(err) => {
                        if let Some(active) = self.account_form.as_mut() {
                            active.error = Some(err);
                        }
                    }
                }
            }
            Message::DeleteAccount(id) => {
                if let Err(err) = self.db.delete_calendar(id) {
                    eprintln!("Failed to delete calendar account: {err}");
                } else {
                    if let Some(ref form) = self.account_form
                        && form.editing_id == Some(id)
                    {
                        self.account_form = None;
                    }
                    self.reload_data();
                }
            }
            Message::ToggleNotificationsEnabled(enabled) => {
                self.settings.notifications_enabled = enabled;
                self.persist_settings();
                if enabled {
                    self.run_notification_check();
                }
            }
            Message::EventLeadTimeChanged(minutes) => {
                self.settings.event_lead_minutes = minutes;
                self.persist_settings();
                self.run_notification_check();
            }
            Message::ToggleReminderNotifications(enabled) => {
                self.settings.reminder_notifications = enabled;
                self.persist_settings();
                if enabled {
                    self.run_notification_check();
                }
            }
            Message::ToggleAlarmSoundEnabled(enabled) => {
                self.settings.alarm_sound_enabled = enabled;
                self.persist_settings();
            }
            Message::AlarmSoundChanged(sound) => {
                self.settings.alarm_sound = sound;
                self.persist_settings();
            }
            Message::PreviewAlarmSound => {
                notifications::play_alarm_sound(self.settings.alarm_sound);
            }
            Message::ToggleUrgentAlarm(enabled) => {
                self.settings.urgent_alarm = enabled;
                self.persist_settings();
            }
            Message::Toggle24hTime(enabled) => {
                self.settings.use_24h_time = enabled;
                self.persist_settings();
            }
            Message::ToggleWeekStartsMonday(enabled) => {
                self.settings.week_starts_monday = enabled;
                self.persist_settings();
                self.reload_data();
            }
            Message::TestNotification => {
                self.test_feedback = Some(match notifications::send_test_notification(&self.settings) {
                    Ok(()) => "Test sent! Check your COSMIC notification popup.".to_string(),
                    Err(err) => err,
                });
            }
            Message::ExportIcs => {
                self.export_feedback = Some(match notifications::export_ics(&self.db) {
                    Ok(path) => format!("Exported to {}", path.display()),
                    Err(err) => err,
                });
            }

            Message::NotificationTick => {
                // Keep "Today" accurate if the app remains open past midnight.
                let now_date = Local::now().date_naive();
                if now_date != self.today {
                    self.today = now_date;
                }
                if self.run_notification_check() > 0 {
                    // Refresh cached event/reminder notification status live.
                    self.reload_data();
                }
            }
        }

        Task::none()
    }

    /// Renders the clean two-pane layout: Month Grid (left) + Selected Day Agenda (right).
    fn view(&self) -> Element<'_, Self::Message> {
        let left_pane = views::month::view(
            self.displayed_year,
            self.displayed_month,
            self.today,
            self.selected_date,
            self.settings.week_starts_monday,
            &self.calendars,
            &self.month_summaries,
        );

        let right_pane = views::agenda::view(
            self.selected_date,
            self.today,
            self.settings.use_24h_time,
            &self.calendars,
            &self.day_events,
            &self.day_reminders,
            &self.search_query,
            &self.search_events,
            &self.search_reminders,
        );

        container(
            row::with_capacity(2)
                .spacing(16)
                .width(Length::Fill)
                .height(Length::Fill)
                .push(left_pane)
                .push(right_pane),
        )
        .padding(18)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// Converts our saved `ThemePreference` into a live `libcosmic` theme switch task.
fn apply_theme_task(pref: ThemePreference) -> Task<Message> {
    let theme = match pref {
        ThemePreference::System => cosmic::theme::system_preference(),
        ThemePreference::Light => cosmic::Theme::light(),
        ThemePreference::Dark => cosmic::Theme::dark(),
    };
    cosmic::command::set_theme(theme)
}
