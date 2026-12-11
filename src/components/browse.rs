use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};

use crate::action::Action;
use crate::clock;
use crate::deck::{CardRef, Deck, Kind, Origin, Subject};
use crate::session::{Scope, SessionKind};
use crate::srs::Phase;

use super::ui::{self, bold};
use super::{AppContext, Component};

/// Parsed browse query: `hist ch:2 kind:mcq origin:pyq salt march`.
#[derive(Debug, Default, PartialEq)]
pub struct Filter {
    subject: Option<Subject>,
    chapter: Option<u8>,
    kind: Option<Kind>,
    origin: Option<Origin>,
    board: Option<bool>,
    words: Vec<String>,
}

impl Filter {
    pub fn parse(q: &str) -> Self {
        let mut f = Filter::default();
        for tok in q.split_whitespace() {
            let lower = tok.to_lowercase();
            if let Some(v) = lower.strip_prefix("ch:") {
                f.chapter = v.parse().ok();
            } else if let Some(v) = lower.strip_prefix("kind:") {
                f.kind = Kind::parse(v);
            } else if let Some(v) = lower.strip_prefix("origin:") {
                f.origin = Origin::parse(v);
            } else if lower == "board" || lower == "internal" {
                f.board = Some(lower == "board");
            } else if matches!(
                lower.as_str(),
                "hist"
                    | "history"
                    | "geo"
                    | "geography"
                    | "pol"
                    | "polsc"
                    | "civics"
                    | "eco"
                    | "econ"
                    | "economics"
            ) {
                f.subject = Subject::parse(&lower);
            } else {
                f.words.push(lower);
            }
        }
        f
    }

    pub fn apply(&self, deck: &Deck) -> Vec<CardRef> {
        deck.all_refs()
            .filter(|r| {
                let ch = &deck.chapter_of(*r).meta;
                let card = deck.get(*r);
                self.subject.is_none_or(|s| s == ch.subject)
                    && self.chapter.is_none_or(|n| n == ch.number)
                    && self.kind.is_none_or(|k| k == card.kind())
                    && self.origin.is_none_or(|o| o == card.origin)
                    && self.board.is_none_or(|b| b == card.is_board())
                    && (self.words.is_empty() || {
                        let hay = card.haystack();
                        self.words.iter().all(|w| hay.contains(w.as_str()))
                    })
            })
            .collect()
    }
}

/// Searchable list of every card with a full preview of the selected one.
#[derive(Debug, Default)]
pub struct BrowseComponent {
    query: String,
    editing: bool,
    selected: usize,
    offset: usize,
    results: Vec<CardRef>,
    dirty: bool,
    preview_scroll: u16,
    /// Mirrors the `include_internal` config: without an explicit `board`/`internal` word in the
    /// query, off-syllabus cards are listed only when the syllabus filter is `all`.
    include_internal: bool,
}

impl BrowseComponent {
    pub fn open(&mut self, query: Option<String>) {
        if let Some(q) = query {
            self.query = q;
        }
        self.dirty = true;
        self.selected = 0;
        self.offset = 0;
        self.editing = false;
    }

    pub fn set_include_internal(&mut self, include_internal: bool) {
        if self.include_internal != include_internal {
            self.include_internal = include_internal;
            self.dirty = true;
        }
    }

    pub fn is_editing(&self) -> bool {
        self.editing
    }

    fn refresh(&mut self, deck: &Deck) {
        if self.dirty {
            let mut filter = Filter::parse(&self.query);
            if filter.board.is_none() && !self.include_internal {
                filter.board = Some(true);
            }
            self.results = filter.apply(deck);
            self.selected = self.selected.min(self.results.len().saturating_sub(1));
            self.dirty = false;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, deck: &Deck) -> Option<Action> {
        self.refresh(deck);
        if self.editing {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.editing = false,
                KeyCode::Backspace => {
                    self.query.pop();
                    self.dirty = true;
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.query.clear();
                    self.dirty = true;
                }
                KeyCode::Char(c) => {
                    self.query.push(c);
                    self.dirty = true;
                    self.selected = 0;
                }
                _ => {}
            }
            return None;
        }
        match key.code {
            KeyCode::Char('/') => self.editing = true,
            KeyCode::Char('j') | KeyCode::Down if self.selected + 1 < self.results.len() => {
                self.selected += 1;
                self.preview_scroll = 0;
            }
            KeyCode::Char('k') | KeyCode::Up if self.selected > 0 => {
                self.selected -= 1;
                self.preview_scroll = 0;
            }
            KeyCode::Char('g') => self.selected = 0,
            KeyCode::Char('G') => self.selected = self.results.len().saturating_sub(1),
            KeyCode::PageDown => self.preview_scroll = self.preview_scroll.saturating_add(5),
            KeyCode::PageUp => self.preview_scroll = self.preview_scroll.saturating_sub(5),
            KeyCode::Enter if !self.results.is_empty() => {
                // Drill the selected card first, then the rest of the results.
                let mut cards = vec![self.results[self.selected]];
                cards.extend(
                    self.results
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != self.selected)
                        .map(|(_, r)| *r),
                );
                return Some(Action::StartSession {
                    scope: Scope::Cards(cards),
                    kind: SessionKind::Cram,
                });
            }
            KeyCode::Char('x') => {
                self.query.clear();
                self.dirty = true;
            }
            KeyCode::Esc | KeyCode::Char('h') => return Some(Action::GoHome),
            _ => {}
        }
        None
    }
}

impl Component for BrowseComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        self.refresh(ctx.deck);
        let area = ui::pad(area, 2, 1);
        let [search, _, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);

        ui::fill(buf, search, t.surface_alt);
        let mut spans = vec![Span::styled("  ⌕  ", Style::new().fg(t.accent))];
        if self.query.is_empty() && !self.editing {
            spans.push(Span::styled(
                "press / to search  ·  hist geo pol eco  ch:3  kind:mcq  origin:sample  board|internal  words…",
                t.dim(),
            ));
        } else {
            spans.push(Span::styled(self.query.clone(), t.base()));
            if self.editing {
                spans.push(Span::styled("▏", Style::new().fg(t.accent)));
            }
        }
        let count = format!("{} cards  ", self.results.len());
        let [left, right] =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(count.len() as u16)])
                .areas(search);
        Paragraph::new(Line::from(spans)).render(left, buf);
        Paragraph::new(Span::styled(count, t.dim())).render(right, buf);

        let (list, preview) = if body.width >= 100 {
            let [l, _, p] = Layout::horizontal([
                Constraint::Percentage(48),
                Constraint::Length(2),
                Constraint::Min(0),
            ])
            .areas(body);
            (l, Some(p))
        } else {
            (body, None)
        };

        let h = list.height as usize;
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + h {
            self.offset = self.selected + 1 - h;
        }
        for (i, r) in self.results.iter().enumerate().skip(self.offset).take(h) {
            let y = list.y + (i - self.offset) as u16;
            let row = Rect::new(list.x, y, list.width, 1);
            let card = ctx.deck.get(*r);
            let ch = &ctx.deck.chapter_of(*r).meta;
            let selected = i == self.selected;
            if selected {
                ui::fill(buf, row, t.surface_alt);
            }
            let state = ctx.states.get(&card.id);
            let dot = match state.map(|s| s.phase) {
                None => Span::styled("○ ", t.dim()),
                Some(Phase::Review) if state.is_some_and(|s| s.is_mature()) => {
                    Span::styled("● ", Style::new().fg(t.correct))
                }
                Some(_) => Span::styled("◐ ", Style::new().fg(t.warn)),
            };
            let tag = format!("{:<6}", card.kind().label());
            let w = (list.width as usize).saturating_sub(18);
            let line = Line::from(vec![
                Span::raw("  "),
                dot,
                Span::styled(
                    format!("{}{:<2} ", &ch.subject.short()[..1], ch.number),
                    Style::new().fg(t.subject(ch.subject)),
                ),
                Span::styled(tag, Style::new().fg(t.accent)),
                Span::styled(
                    ui::truncate(card.headline(), w),
                    if selected { bold(t.text) } else { t.base() },
                ),
            ]);
            Paragraph::new(line).render(row, buf);
            if selected {
                ui::stripe(buf, row, t.subject(ch.subject));
            }
        }
        if self.results.is_empty() {
            Paragraph::new(Line::styled("  no cards match", t.dim())).render(list, buf);
        }

        if let Some(p) = preview
            && let Some(r) = self.results.get(self.selected)
        {
            let card = ctx.deck.get(*r);
            let chapter = ctx.deck.chapter_of(*r);
            ui::fill(buf, p, t.surface);
            ui::stripe(buf, p, t.subject(chapter.meta.subject));
            let inner = ui::pad(
                Rect {
                    x: p.x + 1,
                    width: p.width - 1,
                    ..p
                },
                2,
                1,
            );
            let mut lines = vec![ui::breadcrumb(chapter, card, t), Line::default()];
            lines.push(Line::styled(
                card.topic.to_uppercase(),
                bold(t.subject(chapter.meta.subject)),
            ));
            lines.extend(ui::card_lines(card, t));
            lines.push(Line::default());
            match ctx.states.get(&card.id) {
                Some(s) => lines.push(Line::styled(
                    format!(
                        "due {}  ·  interval {:.0}d  ·  ease {:.2}  ·  {} reviews  ·  {} lapses",
                        clock::humanize_until(s.due, ctx.now),
                        s.interval_days,
                        s.ease,
                        s.reps,
                        s.lapses
                    ),
                    t.dim(),
                )),
                None => lines.push(Line::styled("not studied yet", t.dim())),
            }
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .scroll((self.preview_scroll, 0))
                .style(Style::new().bg(t.surface))
                .render(inner, buf);
        }
    }

    fn hints(&self, _ctx: &AppContext) -> String {
        if self.editing {
            "type to filter  ⏎/Esc done  ctrl-u clear".into()
        } else {
            "/ search  j/k move  ⏎ drill these cards  x clear  PgUp/PgDn preview  Esc home".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::SAMPLE;

    #[test]
    fn filter_tokens() {
        let f = Filter::parse("hist ch:9 kind:mcq origin:pyq Pick");
        assert_eq!(f.subject, Some(Subject::History));
        assert_eq!(f.chapter, Some(9));
        assert_eq!(f.kind, Some(Kind::Mcq));
        assert_eq!(f.origin, Some(Origin::Pyq));
        let deck = Deck::from_sources([("s".to_string(), SAMPLE)]).0;
        assert_eq!(f.apply(&deck).len(), 1);
        assert_eq!(Filter::parse("geo").apply(&deck).len(), 0);
        assert_eq!(Filter::parse("").apply(&deck).len(), 5);
    }

    #[test]
    fn hides_internal_cards_unless_syllabus_all_or_asked() {
        let mixed = SAMPLE.replacen(
            "id = \"hist-09-001\"",
            "id = \"hist-09-001\"\nassessment = \"internal\"",
            1,
        );
        let deck = Deck::from_sources([("s".to_string(), mixed.as_str())]).0;
        let mut b = BrowseComponent::default();
        let count = |b: &mut BrowseComponent, q: &str| {
            b.open(Some(q.to_string()));
            b.refresh(&deck);
            b.results.len()
        };
        assert_eq!(count(&mut b, ""), 4);
        assert_eq!(count(&mut b, "internal"), 1);
        b.set_include_internal(true);
        assert_eq!(count(&mut b, ""), 5);
        assert_eq!(count(&mut b, "board"), 4);
    }
}
