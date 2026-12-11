use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::DefaultTerminal;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::action::{Action, Mode, ToastKind};
use crate::clock;
use crate::commands::{self, Command, RecallArg};
use crate::components::browse::BrowseComponent;
use crate::components::command_line::CommandLineComponent;
use crate::components::home::HomeComponent;
use crate::components::review::ReviewComponent;
use crate::components::stats::{self, StatsComponent};
use crate::components::status_bar::StatusBar;
use crate::components::summary::SummaryComponent;
use crate::components::{AppContext, Component, ui};
use crate::config::{Config, RecallMode};
use crate::db::Database;
use crate::deck::Deck;
use crate::errors::{AppError, Result};
use crate::event::{Event, EventHandler};
use crate::session::{self, Scope, Session, SessionKind};
use crate::srs::{self, CardState};

const TICK_RATE: Duration = Duration::from_millis(500);
const TOAST_DURATION: Duration = Duration::from_secs(3);

struct Toast {
    kind: ToastKind,
    message: String,
    shown_at: Instant,
}

pub struct App {
    db: Database,
    deck: Deck,
    states: HashMap<String, CardState>,
    config: Config,
    config_dir: PathBuf,
    mode: Mode,
    /// Screen to return to when the command line closes.
    prev_mode: Mode,

    home: HomeComponent,
    review: ReviewComponent,
    summary: SummaryComponent,
    browse: BrowseComponent,
    stats: StatsComponent,
    command_line: CommandLineComponent,
    status_bar: StatusBar,

    session: Option<Session>,
    last_session: Option<Session>,
    toast: Option<Toast>,
    streak: u32,
    reviewed_today: usize,

    event_handler: Option<EventHandler>,
    should_quit: bool,
}

impl App {
    pub fn new(db: Database, deck: Deck, config_dir: PathBuf) -> Result<Self> {
        let states = db.load_states()?;
        let config = Config::load(&config_dir.join("config.toml"));
        let mut app = Self {
            db,
            deck,
            states,
            config,
            config_dir,
            mode: Mode::Home,
            prev_mode: Mode::Home,
            home: HomeComponent::default(),
            review: ReviewComponent::default(),
            summary: SummaryComponent,
            browse: BrowseComponent::default(),
            stats: StatsComponent::default(),
            command_line: CommandLineComponent::default(),
            status_bar: StatusBar::default(),
            session: None,
            last_session: None,
            toast: None,
            streak: 0,
            reviewed_today: 0,
            event_handler: None,
            should_quit: false,
        };
        app.refresh_activity()?;
        Ok(app)
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let events = EventHandler::new(TICK_RATE);
        self.draw(terminal)?;
        while let Some(event) = events.next() {
            let action = match event {
                Event::Tick => Action::Tick,
                Event::Resize => Action::Resize,
                Event::Key(key) => Action::Key(key),
            };
            self.process(action);
            if self.should_quit {
                break;
            }
            self.draw(terminal)?;
        }
        self.event_handler = Some(events);
        Ok(())
    }

    pub fn process(&mut self, action: Action) {
        let mut queue = VecDeque::from([action]);
        while let Some(action) = queue.pop_front() {
            if let Some(next) = self.dispatch(action) {
                queue.push_back(next);
            }
        }
    }

    fn dispatch(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::Tick => {
                if self
                    .toast
                    .as_ref()
                    .is_some_and(|t| t.shown_at.elapsed() >= TOAST_DURATION)
                {
                    self.toast = None;
                }
                None
            }
            Action::Resize => None,
            Action::Key(key) => self.handle_key(key),
            Action::Quit => {
                self.should_quit = true;
                None
            }
            Action::EnterCommandMode => {
                self.prev_mode = self.mode;
                self.command_line.reset();
                self.mode = Mode::CommandLine;
                None
            }
            Action::ExitCommandMode => {
                self.mode = self.prev_mode;
                None
            }
            Action::SubmitCommand(text) => {
                self.mode = self.prev_mode;
                match commands::parse(&text) {
                    Ok(cmd) => Some(Action::ExecuteCommand(cmd)),
                    Err(e) => Some(Action::Toast(ToastKind::Error, e.to_string())),
                }
            }
            Action::ExecuteCommand(cmd) => self.execute_command(cmd),
            Action::StartSession { scope, kind } => self.start_session(scope, kind),
            Action::Grade { rating, typed } => self.grade(rating, typed),
            Action::EndSession => {
                self.finish_session();
                None
            }
            Action::ReviewMissed => {
                let missed = self
                    .last_session
                    .as_ref()
                    .map(|s| s.missed())
                    .unwrap_or_default();
                if missed.is_empty() {
                    return Some(Action::Toast(ToastKind::Info, "Nothing missed".into()));
                }
                Some(Action::StartSession {
                    scope: Scope::Cards(missed),
                    kind: SessionKind::Cram,
                })
            }
            Action::GoHome => {
                self.mode = Mode::Home;
                None
            }
            Action::ToggleRecallMode => {
                self.config.recall_mode = self.config.recall_mode.toggled();
                Some(self.save_config(format!("Recall mode: {}", self.config.recall_mode.label())))
            }
            Action::OpenBrowse(q) => {
                self.browse
                    .set_include_internal(self.config.include_internal);
                self.browse.open(q);
                self.mode = Mode::Browse;
                None
            }
            Action::OpenStats => match self.db.reviews_since(clock::now() - 400 * 86_400) {
                Ok(reviews) => {
                    self.stats.set_data(reviews);
                    self.mode = Mode::Stats;
                    None
                }
                Err(e) => Some(Action::Toast(ToastKind::Error, e.to_string())),
            },
            Action::ResetChapter(ci) => {
                let ids: Vec<String> = self
                    .deck
                    .refs_in(ci)
                    .map(|r| self.deck.get(r).id.clone())
                    .collect();
                match self.db.reset_cards(&ids) {
                    Ok(n) => {
                        for id in &ids {
                            self.states.remove(id);
                        }
                        Some(Action::Toast(
                            ToastKind::Success,
                            format!("Reset {n} cards in {}", self.deck.chapters[ci].meta.title),
                        ))
                    }
                    Err(e) => Some(Action::Toast(ToastKind::Error, e.to_string())),
                }
            }
            Action::Toast(kind, message) => {
                self.toast = Some(Toast {
                    kind,
                    message,
                    shown_at: Instant::now(),
                });
                None
            }
            Action::SetTheme(name) => {
                if crate::theme::resolve(&name, &self.config_dir).is_some() {
                    self.config.theme = name.clone();
                    Some(self.save_config(format!("Theme: {name}")))
                } else {
                    Some(Action::Toast(
                        ToastKind::Error,
                        format!(
                            "Unknown theme {name}. Available: {}",
                            crate::theme::available_names(&self.config_dir).join(", ")
                        ),
                    ))
                }
            }
        }
    }

    fn save_config(&self, ok: String) -> Action {
        match self.config.save(&self.config_dir.join("config.toml")) {
            Ok(()) => Action::Toast(ToastKind::Info, ok),
            Err(e) => Action::Toast(ToastKind::Error, format!("{ok} (not saved: {e})")),
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Some(Action::Quit);
        }
        // Screens that take free text get every key first.
        match self.mode {
            Mode::CommandLine => return self.command_line.handle_key(key),
            Mode::Review => {
                return self
                    .review
                    .handle_key(key, &self.deck, self.config.recall_mode);
            }
            Mode::Browse if self.browse.is_editing() => {
                return self.browse.handle_key(key, &self.deck);
            }
            _ => {}
        }
        match key.code {
            KeyCode::Char(':') => return Some(Action::EnterCommandMode),
            KeyCode::Tab => return Some(Action::ToggleRecallMode),
            KeyCode::Char('q') => {
                return Some(if self.mode == Mode::Home {
                    Action::Quit
                } else {
                    Action::GoHome
                });
            }
            _ => {}
        }
        match self.mode {
            Mode::Home => self.home.handle_key(key, &self.deck),
            Mode::Summary => self.summary.handle_key(key),
            Mode::Browse => self.browse.handle_key(key, &self.deck),
            Mode::Stats => self.stats.handle_key(key),
            Mode::Review | Mode::CommandLine => None,
        }
    }

    fn chapter_index(&self, subject: crate::deck::Subject, n: u8) -> Result<usize> {
        self.deck.find_chapter(subject, n).ok_or_else(|| {
            AppError::InvalidCommand(format!("no chapter {n} in {}", subject.name()))
        })
    }

    fn execute_command(&mut self, cmd: Command) -> Option<Action> {
        let result: Result<Option<Action>> = (|| {
            Ok(match cmd {
                Command::Study(None, _) => Some(Action::StartSession {
                    scope: Scope::All,
                    kind: SessionKind::Study,
                }),
                Command::Study(Some(subject), None) => {
                    let cards = self
                        .deck
                        .all_refs()
                        .filter(|r| self.deck.chapter_of(*r).meta.subject == subject)
                        .collect();
                    Some(Action::StartSession {
                        scope: Scope::Cards(cards),
                        kind: SessionKind::Study,
                    })
                }
                Command::Study(Some(subject), Some(n)) => Some(Action::StartSession {
                    scope: Scope::Chapter(self.chapter_index(subject, n)?),
                    kind: SessionKind::Study,
                }),
                Command::Cram(subject, n) => Some(Action::StartSession {
                    scope: Scope::Chapter(self.chapter_index(subject, n)?),
                    kind: SessionKind::Cram,
                }),
                Command::Mode(arg) => {
                    let want = match arg {
                        None => self.config.recall_mode.toggled(),
                        Some(RecallArg::Type) => RecallMode::Type,
                        Some(RecallArg::Flip) => RecallMode::Flip,
                    };
                    if want == self.config.recall_mode {
                        Some(Action::Toast(
                            ToastKind::Info,
                            format!("Already in {} mode", want.label()),
                        ))
                    } else {
                        Some(Action::ToggleRecallMode)
                    }
                }
                Command::Browse(q) => Some(Action::OpenBrowse(q)),
                Command::Stats => Some(Action::OpenStats),
                Command::Home => {
                    if self.session.is_some() {
                        self.finish_session();
                    }
                    Some(Action::GoHome)
                }
                Command::Theme(name) => Some(Action::SetTheme(name)),
                Command::Reset(subject, n) => {
                    Some(Action::ResetChapter(self.chapter_index(subject, n)?))
                }
                Command::Syllabus(arg) => {
                    self.config.include_internal = arg.unwrap_or(!self.config.include_internal);
                    self.browse
                        .set_include_internal(self.config.include_internal);
                    Some(self.save_config(if self.config.include_internal {
                        "Studying board + internally assessed cards".into()
                    } else {
                        "Studying board-exam syllabus only".into()
                    }))
                }
                Command::Quit => Some(Action::Quit),
            })
        })();
        result.unwrap_or_else(|e| Some(Action::Toast(ToastKind::Error, e.to_string())))
    }

    fn new_left(&self, now: i64) -> usize {
        (self.config.new_per_day as usize)
            .saturating_sub(session::new_seen_today(&self.states, now))
    }

    fn start_session(&mut self, scope: Scope, kind: SessionKind) -> Option<Action> {
        let now = clock::now();
        let size = match kind {
            SessionKind::Study => self.config.session_size as usize,
            SessionKind::Cram => usize::MAX,
        };
        let queue = session::build_queue(
            &self.deck,
            &scope,
            kind,
            &self.states,
            now,
            self.new_left(now),
            size,
            self.config.include_internal,
        );
        let Some(first) = queue.first().copied() else {
            let msg = if self.deck.total_cards() == 0 {
                "The deck is empty".to_string()
            } else {
                if !self.config.include_internal
                    && let Scope::Chapter(c) = &scope
                    && self.deck.chapters[*c].cards.iter().all(|k| !k.is_board())
                {
                    "Not in the board syllabus. :syllabus all to study it, or c to cram".to_string()
                } else {
                    "Nothing due here. Press c to cram the chapter anyway".to_string()
                }
            };
            return Some(Action::Toast(ToastKind::Info, msg));
        };
        self.session = Some(Session::new(kind, scope, queue, now));
        self.review.load(first, &self.deck);
        self.mode = Mode::Review;
        None
    }

    fn grade(&mut self, rating: srs::Rating, typed: Option<String>) -> Option<Action> {
        let now = clock::now();
        let ms = self.review.elapsed_ms();
        let session = self.session.as_mut()?;
        let card_ref = session.current()?;
        let id = self.deck.get(card_ref).id.clone();
        let result = match session.kind {
            SessionKind::Study => {
                let prev = self.states.get(&id).copied().unwrap_or_default();
                let next = srs::schedule(&prev, rating, now);
                let r = self.db.record_review(
                    &id,
                    &next,
                    rating,
                    now,
                    ms,
                    self.config.recall_mode.label(),
                    typed.as_deref(),
                );
                if r.is_ok() {
                    self.states.insert(id, next);
                }
                r
            }
            SessionKind::Cram => self.db.log_cram(&id, rating, now, ms),
        };
        session.answer(rating, ms);
        self.reviewed_today += 1;
        let toast = result
            .err()
            .map(|e| Action::Toast(ToastKind::Error, format!("Not saved: {e}")));
        match session.current() {
            Some(next) => self.review.load(next, &self.deck),
            None => self.finish_session(),
        }
        toast
    }

    fn finish_session(&mut self) {
        let Some(session) = self.session.take() else {
            self.mode = Mode::Home;
            return;
        };
        if session.answered.is_empty() {
            self.mode = Mode::Home;
            return;
        }
        self.last_session = Some(session);
        let _ = self.refresh_activity();
        self.mode = Mode::Summary;
    }

    /// Recomputes the streak and today's review count from the log.
    fn refresh_activity(&mut self) -> Result<()> {
        let now = clock::now();
        let reviews = self.db.reviews_since(now - 400 * 86_400)?;
        let days: HashSet<_> = reviews.iter().map(|r| clock::local_date(r.ts)).collect();
        self.streak = stats::streak(&days, clock::local_date(now));
        let today = clock::day_start(now);
        self.reviewed_today = reviews.iter().filter(|r| r.ts >= today).count();
        Ok(())
    }

    fn draw(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        terminal.draw(|frame| {
            let area = frame.area();
            let theme = self.config.resolved_theme(&self.config_dir);
            let now = clock::now();
            let new_left = self.new_left(now);
            let session = match self.mode {
                Mode::Summary => self.last_session.as_ref(),
                _ => self.session.as_ref(),
            };
            let ctx = AppContext {
                mode: self.mode,
                theme: &theme,
                deck: &self.deck,
                states: &self.states,
                now,
                recall: self.config.recall_mode,
                session,
                streak: self.streak,
                reviewed_today: self.reviewed_today,
                new_left,
                include_internal: self.config.include_internal,
            };
            let buf = frame.buffer_mut();
            buf.set_style(area, Style::new().bg(theme.background).fg(theme.text));

            let [main, status] =
                Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);

            let screen = if self.mode == Mode::CommandLine {
                self.prev_mode
            } else {
                self.mode
            };
            let hints = match screen {
                Mode::Home => {
                    self.home.render(main, buf, &ctx);
                    self.home.hints(&ctx)
                }
                Mode::Review => {
                    self.review.render(main, buf, &ctx);
                    self.review.hints(&ctx)
                }
                Mode::Summary => {
                    self.summary.render(main, buf, &ctx);
                    self.summary.hints(&ctx)
                }
                Mode::Browse => {
                    self.browse.render(main, buf, &ctx);
                    self.browse.hints(&ctx)
                }
                Mode::Stats => {
                    self.stats.render(main, buf, &ctx);
                    self.stats.hints(&ctx)
                }
                Mode::CommandLine => String::new(),
            };

            if self.mode == Mode::CommandLine {
                self.command_line.render(status, buf, &ctx);
            } else {
                self.status_bar.hints = hints;
                self.status_bar.render(status, buf, &ctx);
            }

            if let Some(toast) = &self.toast {
                render_toast(buf, area, &theme, toast);
            }

            if self.mode == Mode::CommandLine
                && let Some(pos) = self.command_line.cursor()
            {
                frame.set_cursor_position(pos);
            }
        })?;
        Ok(())
    }

    /// Test hook: current mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }
}

fn render_toast(
    buf: &mut ratatui::buffer::Buffer,
    area: Rect,
    theme: &crate::theme::Theme,
    toast: &Toast,
) {
    let (icon, color) = match toast.kind {
        ToastKind::Info => ("•", theme.accent),
        ToastKind::Success => ("✓", theme.correct),
        ToastKind::Error => ("✗", theme.wrong),
    };
    let text = format!(" {icon}  {} ", toast.message);
    let w = (text.chars().count() as u16 + 3).min(area.width.saturating_sub(2));
    let rect = Rect::new(area.right().saturating_sub(w + 2), area.y + 1, w, 3);
    ui::fill(buf, rect, theme.surface_alt);
    ui::stripe(buf, rect, color);
    Paragraph::new(Line::from(vec![Span::styled(
        text,
        Style::new().fg(theme.text),
    )]))
    .render(Rect::new(rect.x + 1, rect.y + 1, rect.width - 1, 1), buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::SAMPLE;

    fn app() -> App {
        let db = Database::open_in_memory().unwrap();
        let deck = Deck::from_sources([("s".to_string(), SAMPLE)]).0;
        let dir = std::env::temp_dir().join(format!("etudier-app-test-{}", std::process::id()));
        App::new(db, deck, dir).unwrap()
    }

    fn key(c: KeyCode) -> Action {
        Action::Key(KeyEvent::new(c, KeyModifiers::NONE))
    }

    #[test]
    fn study_session_persists_scheduling_and_reaches_summary() {
        let mut app = app();
        app.config.recall_mode = RecallMode::Flip;
        app.process(Action::StartSession {
            scope: Scope::All,
            kind: SessionKind::Study,
        });
        assert_eq!(app.mode(), Mode::Review);
        let n = app.session.as_ref().unwrap().queue.len();
        assert_eq!(n, 5);
        for _ in 0..n {
            app.process(Action::Grade {
                rating: srs::Rating::Easy,
                typed: None,
            });
        }
        assert_eq!(app.mode(), Mode::Summary);
        assert_eq!(app.states.len(), 5);
        assert_eq!(app.db.load_states().unwrap().len(), 5);
        assert_eq!(app.reviewed_today, 5);
        assert_eq!(app.streak, 1);

        // Everything graduated to multi-day intervals, so a new study session finds nothing.
        app.process(key(KeyCode::Enter));
        assert_eq!(app.mode(), Mode::Home);
        app.process(Action::StartSession {
            scope: Scope::All,
            kind: SessionKind::Study,
        });
        assert_eq!(app.mode(), Mode::Home);
        assert!(app.toast.is_some());
    }

    #[test]
    fn cram_does_not_touch_scheduling() {
        let mut app = app();
        app.process(Action::StartSession {
            scope: Scope::Chapter(0),
            kind: SessionKind::Cram,
        });
        app.process(Action::Grade {
            rating: srs::Rating::Good,
            typed: None,
        });
        assert!(app.states.is_empty());
        assert_eq!(app.db.reviews_since(0).unwrap().len(), 1);
    }

    #[test]
    fn command_line_round_trip() {
        let mut app = app();
        app.process(key(KeyCode::Char(':')));
        assert_eq!(app.mode(), Mode::CommandLine);
        for c in "cram hist 9".chars() {
            app.process(key(KeyCode::Char(c)));
        }
        app.process(key(KeyCode::Enter));
        assert_eq!(app.mode(), Mode::Review);
        assert_eq!(app.session.as_ref().unwrap().kind, SessionKind::Cram);
        app.process(key(KeyCode::Esc));
        assert_eq!(app.mode(), Mode::Home);
    }

    #[test]
    fn unknown_command_toasts() {
        let mut app = app();
        app.process(Action::SubmitCommand("nope".into()));
        assert!(matches!(
            app.toast,
            Some(Toast {
                kind: ToastKind::Error,
                ..
            })
        ));
    }
}
