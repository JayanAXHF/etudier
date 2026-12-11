pub mod browse;
pub mod command_line;
pub mod home;
pub mod review;
pub mod stats;
pub mod status_bar;
pub mod summary;
pub mod ui;

use std::collections::HashMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::action::Mode;
use crate::config::RecallMode;
use crate::deck::Deck;
use crate::session::Session;
use crate::srs::CardState;
use crate::theme::Theme;

/// Read-only snapshot of app state handed to every component at render time, as in portside.
pub struct AppContext<'a> {
    pub mode: Mode,
    pub theme: &'a Theme,
    pub deck: &'a Deck,
    pub states: &'a HashMap<String, CardState>,
    pub now: i64,
    pub recall: RecallMode,
    /// The running session (in Review) or the one just finished (in Summary).
    pub session: Option<&'a Session>,
    pub streak: u32,
    pub reviewed_today: usize,
    /// New cards still allowed today under `new_per_day`.
    pub new_left: usize,
    /// Whether off-syllabus (internally assessed) cards count toward study and due numbers.
    pub include_internal: bool,
}

impl AppContext<'_> {
    fn studied(&self, r: &crate::deck::CardRef) -> bool {
        self.include_internal || self.deck.get(*r).is_board()
    }

    /// Due/new/mastery over the whole deck, respecting the syllabus filter.
    pub fn counts_all(&self) -> crate::session::Counts {
        let refs: Vec<_> = self.deck.all_refs().filter(|r| self.studied(r)).collect();
        crate::session::counts(self.deck, refs.into_iter(), self.states, self.now)
    }

    /// Due/new/mastery for one chapter, respecting the syllabus filter.
    pub fn counts_chapter(&self, chapter: usize) -> crate::session::Counts {
        let refs: Vec<_> = self
            .deck
            .refs_in(chapter)
            .filter(|r| self.studied(r))
            .collect();
        crate::session::counts(self.deck, refs.into_iter(), self.states, self.now)
    }
}

/// A screen or panel. Presentation state lives on the component; scheduling and persistence
/// live on `App`. Keys are routed explicitly by `App` (each screen has its own `handle_key`),
/// since screens need deck access to interpret them.
pub trait Component {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext);

    /// Keybind hints for the status bar while this component is active.
    #[allow(unused_variables)]
    fn hints(&self, ctx: &AppContext) -> String {
        String::new()
    }

    /// Terminal cursor position (absolute), if this component wants one shown.
    fn cursor(&self) -> Option<(u16, u16)> {
        None
    }
}
