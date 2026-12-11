//! The review screen: one card at a time, centred on a filled panel with a subject-coloured
//! stripe. Written cards are typed (or recalled and flipped) then self-graded; MCQ, A/R,
//! ordering and matching cards are graded automatically.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};

use crate::action::Action;
use crate::config::RecallMode;
use crate::deck::{AR_OPTIONS, Body, Card, CardRef, Deck, SubQuestion};
use crate::session::{self, SessionKind};
use crate::srs::{self, CardState, Rating};
use crate::theme::Theme;

use super::ui::{self, bold, letter};
use super::{AppContext, Component};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Answering,
    Revealed,
}

#[derive(Debug)]
pub struct ReviewComponent {
    card: Option<CardRef>,
    stage: Stage,
    /// Typed answer for the current written card or case sub-question.
    input: String,
    /// MCQ / A/R: chosen option index.
    choice: Option<usize>,
    /// Chrono: the learner's current order, as indices into the correct list.
    order: Vec<usize>,
    /// Chrono / match: highlighted row.
    cursor: usize,
    /// Chrono: whether the highlighted item moves with j/k.
    grabbed: bool,
    /// Match: display order of the right-hand column.
    right_order: Vec<usize>,
    /// Match: right-hand pair index chosen for each left item.
    assign: Vec<Option<usize>>,
    /// Case: which sub-question is showing, and grades/answers so far.
    sub_idx: usize,
    sub_ratings: Vec<Rating>,
    sub_typed: Vec<String>,
    verdict: Option<bool>,
    scroll: u16,
    started: Instant,
}

impl Default for ReviewComponent {
    fn default() -> Self {
        Self {
            card: None,
            stage: Stage::Answering,
            input: String::new(),
            choice: None,
            order: Vec::new(),
            cursor: 0,
            grabbed: false,
            right_order: Vec::new(),
            assign: Vec::new(),
            sub_idx: 0,
            sub_ratings: Vec::new(),
            sub_typed: Vec::new(),
            verdict: None,
            scroll: 0,
            started: Instant::now(),
        }
    }
}

fn shuffled_not_identity(n: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    if n < 2 {
        return v;
    }
    loop {
        fastrand::shuffle(&mut v);
        if v.iter().enumerate().any(|(i, &x)| i != x) {
            return v;
        }
    }
}

fn correct_index(c: char) -> usize {
    (c as u8).saturating_sub(b'a') as usize
}

impl ReviewComponent {
    /// Prepares the screen for a new card.
    pub fn load(&mut self, card: CardRef, deck: &Deck) {
        *self = Self {
            card: Some(card),
            ..Self::default()
        };
        match &deck.get(card).body {
            Body::Chrono { items, .. } => self.order = shuffled_not_identity(items.len()),
            Body::Match { pairs, .. } => {
                self.right_order = shuffled_not_identity(pairs.len());
                self.assign = vec![None; pairs.len()];
            }
            _ => {}
        }
    }

    pub fn elapsed_ms(&self) -> i64 {
        self.started.elapsed().as_millis() as i64
    }

    /// True while a written answer is being typed, so `App` must not treat letters as hotkeys.
    pub fn is_typing(&self, deck: &Deck, recall: RecallMode) -> bool {
        let Some(r) = self.card else { return false };
        recall == RecallMode::Type
            && self.stage == Stage::Answering
            && matches!(
                deck.get(r).body,
                Body::Flash { .. } | Body::Short { .. } | Body::Long { .. } | Body::Case { .. }
            )
    }

    fn edit_input(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('w') if ctrl => {
                let trimmed = self.input.trim_end().len();
                self.input.truncate(trimmed);
                let cut = self.input.rfind(char::is_whitespace).map_or(0, |i| i + 1);
                self.input.truncate(cut);
            }
            KeyCode::Char('u') if ctrl => self.input.clear(),
            KeyCode::Char(c) if !ctrl => self.input.push(c),
            KeyCode::Backspace => {
                self.input.pop();
            }
            _ => return false,
        }
        true
    }

    fn rating_key(key: KeyEvent) -> Option<Rating> {
        match key.code {
            KeyCode::Char('1') => Some(Rating::Again),
            KeyCode::Char('2') => Some(Rating::Hard),
            KeyCode::Char('3') | KeyCode::Char(' ') | KeyCode::Enter => Some(Rating::Good),
            KeyCode::Char('4') => Some(Rating::Easy),
            _ => None,
        }
    }

    fn typed(&self) -> Option<String> {
        let t = self.input.trim();
        (!t.is_empty()).then(|| t.to_string())
    }

    /// Handles a written answer (or one case sub-question): typing/flipping, then self-grading.
    fn written_key(&mut self, key: KeyEvent, recall: RecallMode) -> Option<Rating> {
        match self.stage {
            Stage::Answering => {
                match recall {
                    RecallMode::Type => {
                        if key.code == KeyCode::Enter {
                            self.stage = Stage::Revealed;
                        } else {
                            self.edit_input(key);
                        }
                    }
                    RecallMode::Flip => {
                        if matches!(key.code, KeyCode::Char(' ') | KeyCode::Enter) {
                            self.stage = Stage::Revealed;
                        }
                    }
                }
                None
            }
            Stage::Revealed => Self::rating_key(key),
        }
    }

    fn objective_continue(&self, key: KeyEvent) -> Option<Action> {
        let correct = self.verdict.unwrap_or(false);
        let rating = match key.code {
            KeyCode::Enter | KeyCode::Char(' ') => {
                session::auto_rating(crate::deck::Kind::Mcq, correct)
            }
            KeyCode::Char('e') if correct => Rating::Easy,
            _ => return None,
        };
        Some(Action::Grade {
            rating,
            typed: None,
        })
    }

    pub fn handle_key(&mut self, key: KeyEvent, deck: &Deck, recall: RecallMode) -> Option<Action> {
        let card = deck.get(self.card?);
        match key.code {
            KeyCode::Esc => return Some(Action::EndSession),
            KeyCode::Tab => return Some(Action::ToggleRecallMode),
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(5);
                return None;
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(5);
                return None;
            }
            _ => {}
        }

        match &card.body {
            Body::Flash { .. } | Body::Short { .. } | Body::Long { .. } => {
                let rating = self.written_key(key, recall)?;
                Some(Action::Grade {
                    rating,
                    typed: self.typed(),
                })
            }
            Body::Case { sub, .. } => {
                let rating = self.written_key(key, recall)?;
                self.sub_ratings.push(rating);
                self.sub_typed.push(self.input.trim().to_string());
                if self.sub_idx + 1 < sub.len() {
                    self.sub_idx += 1;
                    self.stage = Stage::Answering;
                    self.input.clear();
                    None
                } else {
                    let typed = self.sub_typed.join("\n---\n");
                    Some(Action::Grade {
                        rating: Rating::average(&self.sub_ratings),
                        typed: (!typed.trim_matches(['\n', '-']).trim().is_empty())
                            .then_some(typed),
                    })
                }
            }
            Body::Mcq {
                options, correct, ..
            } => self.choice_key(key, options.len(), *correct),
            Body::Ar { correct, .. } => self.choice_key(key, 4, *correct),
            Body::Chrono { items, .. } => match self.stage {
                Stage::Answering => {
                    let n = items.len();
                    match key.code {
                        KeyCode::Char('j') | KeyCode::Down if self.cursor + 1 < n => {
                            if self.grabbed {
                                self.order.swap(self.cursor, self.cursor + 1);
                            }
                            self.cursor += 1;
                        }
                        KeyCode::Char('k') | KeyCode::Up if self.cursor > 0 => {
                            if self.grabbed {
                                self.order.swap(self.cursor, self.cursor - 1);
                            }
                            self.cursor -= 1;
                        }
                        KeyCode::Char(' ') => self.grabbed = !self.grabbed,
                        KeyCode::Enter => {
                            self.grabbed = false;
                            self.verdict = Some(session::grade_order(&self.order));
                            self.stage = Stage::Revealed;
                        }
                        _ => {}
                    }
                    None
                }
                Stage::Revealed => self.objective_continue(key),
            },
            Body::Match { pairs, .. } => match self.stage {
                Stage::Answering => {
                    let n = pairs.len();
                    match key.code {
                        KeyCode::Char('j') | KeyCode::Down if self.cursor + 1 < n => {
                            self.cursor += 1
                        }
                        KeyCode::Char('k') | KeyCode::Up if self.cursor > 0 => self.cursor -= 1,
                        KeyCode::Char(c @ '1'..='9') => {
                            let d = c as usize - '1' as usize;
                            if d < n {
                                // A right-hand item can only be used once: take it from
                                // whichever left item had it.
                                let pick = self.right_order[d];
                                for a in &mut self.assign {
                                    if *a == Some(pick) {
                                        *a = None;
                                    }
                                }
                                self.assign[self.cursor] = Some(pick);
                                if let Some(next) = (0..n)
                                    .map(|i| (self.cursor + i) % n)
                                    .find(|&i| self.assign[i].is_none())
                                {
                                    self.cursor = next;
                                }
                            }
                        }
                        KeyCode::Backspace => self.assign[self.cursor] = None,
                        KeyCode::Enter if self.assign.iter().all(Option::is_some) => {
                            self.verdict = Some(session::grade_match(&self.assign));
                            self.stage = Stage::Revealed;
                        }
                        _ => {}
                    }
                    None
                }
                Stage::Revealed => self.objective_continue(key),
            },
        }
    }

    fn choice_key(&mut self, key: KeyEvent, n: usize, correct: char) -> Option<Action> {
        match self.stage {
            Stage::Answering => {
                let pick = match key.code {
                    KeyCode::Char(c @ 'a'..='d') => Some(c as usize - 'a' as usize),
                    KeyCode::Char(c @ '1'..='4') => Some(c as usize - '1' as usize),
                    _ => None,
                }?;
                if pick < n {
                    self.choice = Some(pick);
                    self.verdict = Some(pick == correct_index(correct));
                    self.stage = Stage::Revealed;
                }
                None
            }
            Stage::Revealed => self.objective_continue(key),
        }
    }
}

/// Rough wrapped height of `lines` at `width`, for sizing stacked sections.
fn wrapped_height(lines: &[Line], width: u16) -> u16 {
    let w = width.max(1) as usize;
    lines
        .iter()
        .map(|l| {
            let n = l.width();
            if n == 0 {
                1
            } else {
                n.div_ceil(w) + usize::from(n > w)
            }
        })
        .sum::<usize>() as u16
}

fn question_style(t: &Theme) -> Style {
    Style::new().fg(t.text).add_modifier(Modifier::BOLD)
}

/// Draws a typed-answer box: a filled area with the text and a caret.
fn input_box(buf: &mut Buffer, area: Rect, t: &Theme, text: &str, placeholder: &str) {
    ui::fill(buf, area, t.surface_alt);
    let inner = ui::pad(area, 2, 1);
    let line = if text.is_empty() {
        Line::from(vec![
            Span::styled("▏", Style::new().fg(t.accent)),
            Span::styled(
                placeholder.to_string(),
                t.dim().add_modifier(Modifier::ITALIC),
            ),
        ])
    } else {
        Line::from(vec![
            Span::styled(text.to_string(), t.base()),
            Span::styled("▏", Style::new().fg(t.accent)),
        ])
    };
    // Keep the caret visible for long answers by scrolling to the last rows.
    let h = wrapped_height(std::slice::from_ref(&line), inner.width);
    let scroll = h.saturating_sub(inner.height);
    Paragraph::new(line)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0))
        .render(inner, buf);
}

impl ReviewComponent {
    fn grade_row(&self, ctx: &AppContext, card: &Card) -> Line<'static> {
        let t = ctx.theme;
        let cram = ctx.session.is_some_and(|s| s.kind == SessionKind::Cram);
        let state = ctx.states.get(&card.id).copied().unwrap_or_default();
        let mut spans = Vec::new();
        for (rating, color) in [
            (Rating::Again, t.wrong),
            (Rating::Hard, t.warn),
            (Rating::Good, t.correct),
            (Rating::Easy, t.accent),
        ] {
            spans.push(Span::styled(
                format!(" {} ", rating as u8),
                Style::new()
                    .bg(color)
                    .fg(t.surface)
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(format!(" {}", rating.label()), bold(color)));
            if !cram && !matches!(card.body, Body::Case { .. }) {
                let next: CardState = srs::schedule(&state, rating, ctx.now);
                spans.push(Span::styled(
                    format!(" {}", crate::clock::humanize_until(next.due, ctx.now)),
                    t.dim(),
                ));
            }
            spans.push(Span::raw("     "));
        }
        Line::from(spans)
    }

    fn verdict_line(&self, t: &Theme, answer_hint: Option<String>) -> Line<'static> {
        match self.verdict {
            Some(true) => Line::from(vec![
                Span::styled("✓ Correct", bold(t.correct)),
                Span::styled("      ⏎ next   e too easy", t.dim()),
            ]),
            _ => {
                let mut spans = vec![Span::styled("✗ Not quite", bold(t.wrong))];
                if let Some(h) = answer_hint {
                    spans.push(Span::styled(format!("  ·  {h}"), t.base()));
                }
                spans.push(Span::styled("      ⏎ next", t.dim()));
                Line::from(spans)
            }
        }
    }

    /// Model answer + key points. With a typed answer, each point is marked by whether the typed
    /// answer seems to cover it.
    fn model_answer_lines(
        &self,
        t: &Theme,
        answer: &str,
        points: &[String],
        typed: Option<&str>,
    ) -> Vec<Line<'static>> {
        let mut lines = vec![Line::styled("model answer", t.dim())];
        lines.extend(ui::prose(answer, t.base(), t.accent));
        if !points.is_empty() {
            lines.push(Line::default());
            let covered = typed.map(|a| {
                points
                    .iter()
                    .filter(|p| session::covers_point(a, p))
                    .count()
            });
            let mut header = vec![Span::styled("key points", t.dim())];
            if let Some(n) = covered {
                header.push(Span::styled(
                    format!("   {n}/{} mentioned", points.len()),
                    bold(if n == points.len() { t.correct } else { t.warn }),
                ));
            }
            lines.push(Line::from(header));
            for p in points {
                let (mark, color) = match typed {
                    Some(a) if session::covers_point(a, p) => ("● ", t.correct),
                    Some(_) => ("○ ", t.muted),
                    None => ("◆ ", t.accent),
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {mark}"), Style::new().fg(color)),
                    Span::styled(p.clone(), t.base()),
                ]));
            }
        }
        lines
    }

    /// Prompt + answering UI + reveal for a written question. Shared by flash/short/long cards
    /// and by each case sub-question.
    #[allow(clippy::too_many_arguments)]
    fn render_written(
        &self,
        area: Rect,
        buf: &mut Buffer,
        ctx: &AppContext,
        card: &Card,
        mut header: Vec<Line<'static>>,
        answer: &str,
        points: &[String],
    ) {
        let t = ctx.theme;
        let [main, _, footer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);

        match self.stage {
            Stage::Answering => {
                if ctx.recall == RecallMode::Type {
                    let h = wrapped_height(&header, main.width).min(main.height.saturating_sub(5));
                    let [q, _, input] = Layout::vertical([
                        Constraint::Length(h),
                        Constraint::Length(1),
                        Constraint::Min(3),
                    ])
                    .areas(main);
                    Paragraph::new(header)
                        .wrap(Wrap { trim: false })
                        .scroll((self.scroll, 0))
                        .render(q, buf);
                    let input = Rect {
                        height: input.height.min(10),
                        ..input
                    };
                    input_box(buf, input, t, &self.input, "type your answer…");
                    Paragraph::new(Line::styled(
                        "⏎ check   ctrl-w delete word   ctrl-u clear   Tab flip mode",
                        t.dim(),
                    ))
                    .render(footer, buf);
                } else {
                    header.push(Line::default());
                    header.push(Line::styled(
                        "recall it, then press space",
                        t.dim().add_modifier(Modifier::ITALIC),
                    ));
                    Paragraph::new(header)
                        .wrap(Wrap { trim: false })
                        .scroll((self.scroll, 0))
                        .render(main, buf);
                    Paragraph::new(Line::styled("space reveal   Tab type mode", t.dim()))
                        .render(footer, buf);
                }
            }
            Stage::Revealed => {
                let typed = self.typed();
                let h = wrapped_height(&header, main.width).min(main.height / 3);
                let [q, _, rest] = Layout::vertical([
                    Constraint::Length(h),
                    Constraint::Length(1),
                    Constraint::Min(0),
                ])
                .areas(main);
                Paragraph::new(header)
                    .wrap(Wrap { trim: false })
                    .render(q, buf);
                let model = self.model_answer_lines(t, answer, points, typed.as_deref());
                match typed {
                    Some(typed) if rest.width >= 80 => {
                        let [left, _, right] = Layout::horizontal([
                            Constraint::Percentage(42),
                            Constraint::Length(3),
                            Constraint::Min(0),
                        ])
                        .areas(rest);
                        ui::fill(buf, left, t.surface_alt);
                        let mut yours = vec![Line::styled("your answer", t.dim())];
                        yours.push(Line::styled(typed, t.base()));
                        Paragraph::new(yours)
                            .wrap(Wrap { trim: false })
                            .render(ui::pad(left, 2, 1), buf);
                        Paragraph::new(model)
                            .wrap(Wrap { trim: false })
                            .scroll((self.scroll, 0))
                            .render(ui::pad(right, 0, 1), buf);
                    }
                    Some(typed) => {
                        let mut lines = vec![
                            Line::styled("your answer", t.dim()),
                            Line::styled(typed, Style::new().fg(t.muted)),
                            Line::default(),
                        ];
                        lines.extend(model);
                        Paragraph::new(lines)
                            .wrap(Wrap { trim: false })
                            .scroll((self.scroll, 0))
                            .render(rest, buf);
                    }
                    None => {
                        Paragraph::new(model)
                            .wrap(Wrap { trim: false })
                            .scroll((self.scroll, 0))
                            .render(rest, buf);
                    }
                }
                Paragraph::new(self.grade_row(ctx, card)).render(footer, buf);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_case(
        &self,
        area: Rect,
        buf: &mut Buffer,
        ctx: &AppContext,
        card: &Card,
        title: Option<&str>,
        passage: &str,
        sub: &[SubQuestion],
    ) {
        let t = ctx.theme;
        let mut top: Vec<Line> = Vec::new();
        if let Some(title) = title {
            top.push(Line::styled(title.to_string(), bold(t.text)));
        }
        top.extend(ui::prose(
            passage,
            Style::new().fg(t.muted).add_modifier(Modifier::ITALIC),
            t.accent,
        ));
        let passage_h = wrapped_height(&top, area.width.saturating_sub(2)).min(area.height / 2);
        let [p, _, rest] = Layout::vertical([
            Constraint::Length(passage_h),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);
        ui::stripe(buf, p, t.surface_alt);
        Paragraph::new(top)
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(
                Rect {
                    x: p.x + 2,
                    width: p.width.saturating_sub(2),
                    ..p
                },
                buf,
            );

        let Some(q) = sub.get(self.sub_idx) else {
            return;
        };
        let mut progress = vec![Span::styled(
            format!("question {} of {}", self.sub_idx + 1, sub.len()),
            t.dim(),
        )];
        if q.marks > 1 {
            progress.push(Span::styled(format!("  ·  {} marks", q.marks), t.dim()));
        }
        for r in &self.sub_ratings {
            let c = match r {
                Rating::Again => t.wrong,
                Rating::Hard => t.warn,
                _ => t.correct,
            };
            progress.push(Span::styled(" ●", Style::new().fg(c)));
        }
        let header = vec![
            Line::from(progress),
            Line::styled(q.prompt.clone(), question_style(t)),
        ];
        self.render_written(rest, buf, ctx, card, header, &q.answer, &q.points);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_choice(
        &self,
        area: Rect,
        buf: &mut Buffer,
        ctx: &AppContext,
        card: &Card,
        mut lines: Vec<Line<'static>>,
        options: &[String],
        correct: char,
    ) {
        let t = ctx.theme;
        let right = correct_index(correct);
        lines.push(Line::default());
        for (i, o) in options.iter().enumerate() {
            let (key_style, text_style, mark) = match (self.stage, self.choice) {
                (Stage::Revealed, _) if i == right => (
                    Style::new()
                        .bg(t.correct)
                        .fg(t.surface)
                        .add_modifier(Modifier::BOLD),
                    bold(t.correct),
                    " ✓",
                ),
                (Stage::Revealed, Some(c)) if c == i => (
                    Style::new()
                        .bg(t.wrong)
                        .fg(t.surface)
                        .add_modifier(Modifier::BOLD),
                    Style::new().fg(t.wrong).add_modifier(Modifier::CROSSED_OUT),
                    " ✗",
                ),
                (Stage::Revealed, _) => (Style::new().fg(t.muted), t.dim(), ""),
                _ => (
                    Style::new()
                        .bg(t.surface_alt)
                        .fg(t.accent)
                        .add_modifier(Modifier::BOLD),
                    t.base(),
                    "",
                ),
            };
            lines.push(Line::from(vec![
                Span::styled(format!(" {} ", letter(i)), key_style),
                Span::styled(format!("  {o}"), text_style),
                Span::styled(mark, text_style),
            ]));
            lines.push(Line::default());
        }
        if self.stage == Stage::Revealed
            && let Some(e) = &card.explain
        {
            lines.push(Line::styled("why", t.dim()));
            lines.extend(ui::prose(e, t.base(), t.accent));
        }
        let [main, _, footer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(main, buf);
        let foot = match self.stage {
            Stage::Answering => Line::styled("a–d choose", t.dim()),
            Stage::Revealed => self.verdict_line(t, None),
        };
        Paragraph::new(foot).render(footer, buf);
    }

    fn render_chrono(
        &self,
        area: Rect,
        buf: &mut Buffer,
        ctx: &AppContext,
        card: &Card,
        prompt: &str,
        items: &[String],
    ) {
        let t = ctx.theme;
        let mut lines = vec![
            Line::styled(prompt.to_string(), question_style(t)),
            Line::styled("earliest at the top", t.dim()),
            Line::default(),
        ];
        for (row, &idx) in self.order.iter().enumerate() {
            let selected = self.stage == Stage::Answering && row == self.cursor;
            let (num_style, text_style) = match self.stage {
                Stage::Revealed if idx == row => (bold(t.correct), t.base()),
                Stage::Revealed => (bold(t.wrong), Style::new().fg(t.wrong)),
                _ if selected && self.grabbed => (
                    Style::new()
                        .bg(t.accent)
                        .fg(t.surface)
                        .add_modifier(Modifier::BOLD),
                    bold(t.accent),
                ),
                _ if selected => (bold(t.accent), bold(t.text)),
                _ => (t.dim(), t.base()),
            };
            let marker = if selected { "▌" } else { " " };
            let mut spans = vec![
                Span::styled(marker, Style::new().fg(t.accent)),
                Span::styled(format!(" {} ", row + 1), num_style),
                Span::styled(format!(" {}", items[idx]), text_style),
            ];
            if self.stage == Stage::Revealed && idx != row {
                spans.push(Span::styled(
                    format!("   → belongs at {}", idx + 1),
                    t.dim(),
                ));
            }
            lines.push(Line::from(spans));
        }
        if self.stage == Stage::Revealed
            && let Some(e) = &card.explain
        {
            lines.push(Line::default());
            lines.push(Line::styled("why", t.dim()));
            lines.extend(ui::prose(e, t.base(), t.accent));
        }
        let [main, _, footer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(main, buf);
        let foot = match self.stage {
            Stage::Answering if self.grabbed => {
                Line::styled("j/k move item   space drop   ⏎ check", t.dim())
            }
            Stage::Answering => Line::styled("j/k select   space pick up   ⏎ check", t.dim()),
            Stage::Revealed => self.verdict_line(t, None),
        };
        Paragraph::new(foot).render(footer, buf);
    }

    fn render_match(
        &self,
        area: Rect,
        buf: &mut Buffer,
        ctx: &AppContext,
        card: &Card,
        prompt: &str,
        pairs: &[[String; 2]],
    ) {
        let t = ctx.theme;
        let mut lines = vec![
            Line::styled(prompt.to_string(), question_style(t)),
            Line::default(),
        ];
        let left_w = pairs
            .iter()
            .map(|[l, _]| l.chars().count())
            .max()
            .unwrap_or(0)
            .min(40);
        for (i, [l, _]) in pairs.iter().enumerate() {
            let selected = self.stage == Stage::Answering && i == self.cursor;
            let chosen = self.assign.get(i).copied().flatten();
            let slot_num = chosen.and_then(|c| self.right_order.iter().position(|&x| x == c));
            let slot = match slot_num {
                Some(n) => format!(" {} ", n + 1),
                None => " · ".into(),
            };
            let slot_style = match self.stage {
                Stage::Revealed if chosen == Some(i) => Style::new()
                    .bg(t.correct)
                    .fg(t.surface)
                    .add_modifier(Modifier::BOLD),
                Stage::Revealed => Style::new()
                    .bg(t.wrong)
                    .fg(t.surface)
                    .add_modifier(Modifier::BOLD),
                _ if selected => Style::new()
                    .bg(t.accent)
                    .fg(t.surface)
                    .add_modifier(Modifier::BOLD),
                _ => Style::new().bg(t.surface_alt).fg(t.accent),
            };
            let mut spans = vec![
                Span::styled(if selected { "▌" } else { " " }, Style::new().fg(t.accent)),
                Span::styled(
                    format!(" {:<left_w$}  ", ui::truncate(l, left_w)),
                    if selected { bold(t.text) } else { t.base() },
                ),
                Span::styled(slot, slot_style),
            ];
            if self.stage == Stage::Revealed {
                spans.push(Span::styled(
                    format!("  {}", pairs[i][1]),
                    if chosen == Some(i) {
                        t.base()
                    } else {
                        bold(t.correct)
                    },
                ));
            }
            lines.push(Line::from(spans));
        }
        if self.stage == Stage::Answering {
            lines.push(Line::default());
            for (n, &pi) in self.right_order.iter().enumerate() {
                let used = self.assign.contains(&Some(pi));
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {} ", n + 1),
                        if used { t.dim() } else { bold(t.accent) },
                    ),
                    Span::styled(
                        format!(" {}", pairs[pi][1]),
                        if used { t.dim() } else { t.base() },
                    ),
                ]));
            }
        } else if let Some(e) = &card.explain {
            lines.push(Line::default());
            lines.push(Line::styled("why", t.dim()));
            lines.extend(ui::prose(e, t.base(), t.accent));
        }
        let [main, _, footer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(main, buf);
        let foot = match self.stage {
            Stage::Answering => {
                Line::styled("j/k select   1–9 assign   ⌫ clear   ⏎ check", t.dim())
            }
            Stage::Revealed => self.verdict_line(t, None),
        };
        Paragraph::new(foot).render(footer, buf);
    }
}

impl Component for ReviewComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let Some(r) = self.card else { return };
        let card = ctx.deck.get(r);
        let chapter = ctx.deck.chapter_of(r);
        let color = t.subject(chapter.meta.subject);

        let col = ui::column(ui::pad(area, 2, 1), 110);
        let [crumb, _, panel, _, progress] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(8),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(col);

        Paragraph::new(ui::breadcrumb(chapter, card, t)).render(crumb, buf);

        ui::fill(buf, panel, t.surface);
        ui::stripe(buf, panel, color);
        let inner = ui::pad(
            Rect {
                x: panel.x + 1,
                width: panel.width.saturating_sub(1),
                ..panel
            },
            3,
            1,
        );

        let topic = Line::styled(
            card.topic.to_uppercase(),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        );
        match &card.body {
            Body::Flash { prompt, answer } => {
                let header = vec![
                    topic,
                    Line::default(),
                    Line::styled(prompt.clone(), question_style(t)),
                ];
                self.render_written(inner, buf, ctx, card, header, answer, &[]);
            }
            Body::Short {
                prompt,
                answer,
                points,
            }
            | Body::Long {
                prompt,
                answer,
                points,
            } => {
                let header = vec![
                    topic,
                    Line::default(),
                    Line::styled(prompt.clone(), question_style(t)),
                ];
                self.render_written(inner, buf, ctx, card, header, answer, points);
            }
            Body::Mcq {
                prompt,
                options,
                correct,
            } => {
                let lines = vec![
                    topic,
                    Line::default(),
                    Line::styled(prompt.clone(), question_style(t)),
                ];
                self.render_choice(inner, buf, ctx, card, lines, options, *correct);
            }
            Body::Ar {
                assertion,
                reason,
                correct,
            } => {
                let lines = vec![
                    topic,
                    Line::default(),
                    Line::from(vec![
                        Span::styled("Assertion  ", bold(t.accent)),
                        Span::styled(assertion.clone(), question_style(t)),
                    ]),
                    Line::default(),
                    Line::from(vec![
                        Span::styled("Reason     ", bold(t.accent)),
                        Span::styled(reason.clone(), question_style(t)),
                    ]),
                ];
                let options: Vec<String> = AR_OPTIONS.iter().map(|s| s.to_string()).collect();
                self.render_choice(inner, buf, ctx, card, lines, &options, *correct);
            }
            Body::Case {
                title,
                passage,
                sub,
            } => {
                self.render_case(inner, buf, ctx, card, title.as_deref(), passage, sub);
            }
            Body::Chrono { prompt, items } => {
                self.render_chrono(inner, buf, ctx, card, prompt, items)
            }
            Body::Match { prompt, pairs } => {
                self.render_match(inner, buf, ctx, card, prompt, pairs)
            }
        }

        if let Some(s) = ctx.session {
            let label = format!(
                "  {}/{}{}",
                s.pos + 1,
                s.queue.len(),
                if s.kind == SessionKind::Cram {
                    "  cram"
                } else {
                    ""
                }
            );
            let w = (progress.width as usize).saturating_sub(label.chars().count() + 1);
            let mut spans = ui::bar(w, s.progress(), color, t.surface_alt);
            spans.push(Span::styled(label, t.dim()));
            Paragraph::new(Line::from(spans)).render(progress, buf);
        }
    }

    fn hints(&self, _ctx: &AppContext) -> String {
        "Esc end session  Tab type/flip  PgUp/PgDn scroll".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::SAMPLE;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn deck() -> Deck {
        Deck::from_sources([("s".to_string(), SAMPLE)]).0
    }

    #[test]
    fn typed_flash_reveals_then_grades_with_text() {
        let deck = deck();
        let mut r = ReviewComponent::default();
        r.load(deck.lookup("hist-09-001").unwrap(), &deck);
        assert!(r.is_typing(&deck, RecallMode::Type));
        for c in "my answer".chars() {
            assert!(
                r.handle_key(key(KeyCode::Char(c)), &deck, RecallMode::Type)
                    .is_none()
            );
        }
        assert!(
            r.handle_key(key(KeyCode::Enter), &deck, RecallMode::Type)
                .is_none()
        );
        let a = r.handle_key(key(KeyCode::Char('4')), &deck, RecallMode::Type);
        assert!(
            matches!(a, Some(Action::Grade { rating: Rating::Easy, typed: Some(t) }) if t == "my answer")
        );
    }

    #[test]
    fn mcq_wrong_answer_grades_again() {
        let deck = deck();
        let mut r = ReviewComponent::default();
        r.load(deck.lookup("hist-09-002").unwrap(), &deck);
        assert!(
            r.handle_key(key(KeyCode::Char('a')), &deck, RecallMode::Flip)
                .is_none()
        );
        assert_eq!(r.verdict, Some(false));
        // `e` is ignored when wrong.
        assert!(
            r.handle_key(key(KeyCode::Char('e')), &deck, RecallMode::Flip)
                .is_none()
        );
        let a = r.handle_key(key(KeyCode::Enter), &deck, RecallMode::Flip);
        assert!(matches!(
            a,
            Some(Action::Grade {
                rating: Rating::Again,
                ..
            })
        ));
    }

    #[test]
    fn match_assigns_by_number_and_grades() {
        let deck = deck();
        let mut r = ReviewComponent::default();
        r.load(deck.lookup("hist-09-005").unwrap(), &deck);
        // Assign each left item its correct partner by finding it in the shuffled column.
        for i in 0..3 {
            r.cursor = i;
            let n = r.right_order.iter().position(|&x| x == i).unwrap();
            let c = char::from_digit(n as u32 + 1, 10).unwrap();
            r.handle_key(key(KeyCode::Char(c)), &deck, RecallMode::Flip);
        }
        r.handle_key(key(KeyCode::Enter), &deck, RecallMode::Flip);
        assert_eq!(r.verdict, Some(true));
    }

    #[test]
    fn case_averages_sub_grades() {
        let deck = deck();
        let mut r = ReviewComponent::default();
        r.load(deck.lookup("hist-09-004").unwrap(), &deck);
        r.handle_key(key(KeyCode::Char(' ')), &deck, RecallMode::Flip);
        let a = r.handle_key(key(KeyCode::Char('2')), &deck, RecallMode::Flip);
        assert!(matches!(
            a,
            Some(Action::Grade {
                rating: Rating::Hard,
                typed: None
            })
        ));
    }

    #[test]
    fn chrono_starts_shuffled() {
        assert!(
            shuffled_not_identity(4)
                .iter()
                .enumerate()
                .any(|(i, &x)| i != x)
        );
    }
}
