use crossterm::event::KeyEvent;

use crate::commands::Command;
use crate::session::{Scope, SessionKind};
use crate::srs::Rating;

/// Which screen (or input) currently owns raw key input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Home,
    Review,
    Summary,
    Browse,
    Stats,
    CommandLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

/// The single message type flowing through the event loop, as in portside: raw events become
/// actions, `App` handles the state-changing ones, components handle presentation.
#[derive(Debug, Clone)]
pub enum Action {
    Tick,
    Key(KeyEvent),
    Resize,
    Quit,

    SubmitCommand(String),
    ExecuteCommand(Command),
    EnterCommandMode,
    ExitCommandMode,

    StartSession {
        scope: Scope,
        kind: SessionKind,
    },
    /// The learner's verdict on the current card (self-graded, or auto-graded and confirmed).
    Grade {
        rating: Rating,
        typed: Option<String>,
    },
    EndSession,
    /// Re-run the previous session's missed cards as a cram.
    ReviewMissed,
    GoHome,

    ToggleRecallMode,
    OpenBrowse(Option<String>),
    OpenStats,
    ResetChapter(usize),

    Toast(ToastKind, String),
    SetTheme(String),
}
