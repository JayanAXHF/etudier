use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};
use tui_big_text::{BigText, PixelSize};

use crate::action::Action;
use crate::deck::{Deck, Kind, Subject};
use crate::session::{Scope, SessionKind};

use super::ui::{self, bold};
use super::{AppContext, Component};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    AllDue,
    Header(Subject),
    Chapter(usize),
    Gap,
}

impl Row {
    fn selectable(self) -> bool {
        matches!(self, Row::AllDue | Row::Chapter(_))
    }
}

/// The landing screen: every chapter grouped by subject with a mastery bar and due count, and a
/// detail pane for the selected chapter.
#[derive(Debug, Default)]
pub struct HomeComponent {
    selected: usize,
    offset: usize,
}

fn rows(deck: &Deck) -> Vec<Row> {
    let mut rows = vec![Row::AllDue, Row::Gap];
    for subject in Subject::ALL {
        let chapters: Vec<usize> = deck
            .chapters
            .iter()
            .enumerate()
            .filter(|(_, c)| c.meta.subject == subject)
            .map(|(i, _)| i)
            .collect();
        if chapters.is_empty() {
            continue;
        }
        rows.push(Row::Header(subject));
        rows.extend(chapters.into_iter().map(Row::Chapter));
        rows.push(Row::Gap);
    }
    rows
}

impl HomeComponent {
    fn selected_row(&self, deck: &Deck) -> Row {
        rows(deck)
            .get(self.selected)
            .copied()
            .unwrap_or(Row::AllDue)
    }

    pub fn selected_chapter(&self, deck: &Deck) -> Option<usize> {
        match self.selected_row(deck) {
            Row::Chapter(c) => Some(c),
            _ => None,
        }
    }

    fn step(&mut self, deck: &Deck, delta: isize) {
        let rows = rows(deck);
        let mut i = self.selected as isize;
        loop {
            i += delta;
            if i < 0 || i >= rows.len() as isize {
                return;
            }
            if rows[i as usize].selectable() {
                self.selected = i as usize;
                return;
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, deck: &Deck) -> Option<Action> {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.step(deck, 1),
            KeyCode::Char('k') | KeyCode::Up => self.step(deck, -1),
            KeyCode::Char('g') | KeyCode::Home => self.selected = 0,
            KeyCode::Char('G') | KeyCode::End => {
                self.selected = rows(deck).len();
                self.step(deck, -1);
            }
            KeyCode::Enter | KeyCode::Char('l') => {
                let scope = match self.selected_row(deck) {
                    Row::Chapter(c) => Scope::Chapter(c),
                    _ => Scope::All,
                };
                return Some(Action::StartSession {
                    scope,
                    kind: SessionKind::Study,
                });
            }
            KeyCode::Char('a') => {
                return Some(Action::StartSession {
                    scope: Scope::All,
                    kind: SessionKind::Study,
                });
            }
            KeyCode::Char('c') => {
                let c = self.selected_chapter(deck)?;
                return Some(Action::StartSession {
                    scope: Scope::Chapter(c),
                    kind: SessionKind::Cram,
                });
            }
            KeyCode::Char('b') | KeyCode::Char('/') => {
                let q = self.selected_chapter(deck).map(|c| {
                    let m = &deck.chapters[c].meta;
                    format!("{} ch:{}", m.subject.short(), m.number)
                });
                return Some(Action::OpenBrowse(q));
            }
            KeyCode::Char('s') => return Some(Action::OpenStats),
            _ => {}
        }
        None
    }

    fn render_header(&self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let [title_area, _, meta_area] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        BigText::builder()
            .pixel_size(PixelSize::Quadrant)
            .style(Style::new().fg(t.accent))
            .lines(vec![Line::from("etudier")])
            .build()
            .render(title_area, buf);

        let all = ctx.counts_all();
        let sep = Span::styled("   ", t.dim());
        let line = Line::from(vec![
            Span::styled("Class 10 Social Science", t.base()),
            Span::styled(format!("  ·  {} cards", all.total), t.dim()),
            sep.clone(),
            Span::styled(
                format!("{}", all.due),
                bold(if all.due > 0 { t.warn } else { t.muted }),
            ),
            Span::styled(" due", t.dim()),
            sep.clone(),
            Span::styled(format!("{}", all.new.min(ctx.new_left)), bold(t.accent)),
            Span::styled(" new today", t.dim()),
            sep.clone(),
            Span::styled(format!("{}", ctx.reviewed_today), bold(t.correct)),
            Span::styled(" reviewed", t.dim()),
            sep,
            Span::styled(format!("{}d", ctx.streak), bold(t.history)),
            Span::styled(" streak", t.dim()),
        ]);
        Paragraph::new(line).render(meta_area, buf);
    }

    fn render_list(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let rows = rows(ctx.deck);
        let height = area.height as usize;
        if self.selected < self.offset {
            self.offset = self.selected.saturating_sub(1);
        } else if self.selected >= self.offset + height {
            self.offset = self.selected + 1 - height;
        }
        let bar_w = 12usize;
        let count_w = 10usize;
        let title_w = (area.width as usize).saturating_sub(6 + bar_w + count_w + 4);

        for (i, row) in rows.iter().enumerate().skip(self.offset).take(height) {
            let y = area.y + (i - self.offset) as u16;
            let line_area = Rect::new(area.x, y, area.width, 1);
            let selected = i == self.selected;
            let line = match *row {
                Row::Gap => Line::default(),
                Row::Header(s) => Line::from(vec![
                    Span::raw("  "),
                    Span::styled(s.name().to_uppercase(), bold(t.subject(s))),
                    Span::styled(format!("   {}", s.book()), t.dim()),
                ]),
                Row::AllDue => {
                    let c = ctx.counts_all();
                    let style = if selected { bold(t.text) } else { t.base() };
                    Line::from(vec![
                        Span::raw("  "),
                        Span::styled("Everything due", style),
                        Span::styled(
                            format!("   {} due · {} new", c.due, c.new.min(ctx.new_left)),
                            t.dim(),
                        ),
                    ])
                }
                Row::Chapter(ci) => {
                    let ch = &ctx.deck.chapters[ci];
                    let color = t.subject(ch.meta.subject);
                    let c = ctx.counts_chapter(ci);
                    let off_syllabus = !ctx.include_internal && c.total == 0;
                    let title_style = match (selected, off_syllabus) {
                        (true, _) => bold(t.text),
                        (false, true) => t.dim(),
                        (false, false) => t.base(),
                    };
                    let title = ui::truncate(&ch.meta.title, title_w);
                    let mut spans = vec![
                        Span::styled(format!("  {:>2}  ", ch.meta.number), t.dim()),
                        Span::styled(format!("{title:<title_w$}"), title_style),
                        Span::raw("  "),
                    ];
                    if off_syllabus {
                        spans.push(Span::styled(
                            format!("{:<bar_w$}", "internal only"),
                            t.dim(),
                        ));
                    } else {
                        spans.extend(ui::bar(bar_w, c.mastery, color, t.surface_alt));
                    }
                    let due = if c.due > 0 {
                        Span::styled(format!("{:>4}", c.due), bold(t.warn))
                    } else {
                        Span::styled(format!("{:>4}", "·"), t.dim())
                    };
                    spans.push(due);
                    spans.push(Span::styled(format!("{:>5}", ch.cards.len()), t.dim()));
                    Line::from(spans)
                }
            };
            if selected {
                ui::fill(buf, line_area, t.surface_alt);
                let color = match *row {
                    Row::Chapter(ci) => t.subject(ctx.deck.chapters[ci].meta.subject),
                    _ => t.accent,
                };
                Paragraph::new(line).render(line_area, buf);
                ui::stripe(buf, line_area, color);
            } else {
                Paragraph::new(line).render(line_area, buf);
            }
        }
    }

    fn render_detail(&self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        ui::fill(buf, area, t.surface);
        let inner = ui::pad(area, 3, 1);
        let mut lines: Vec<Line> = Vec::new();
        let key = |k: &str, label: &str| {
            vec![
                Span::styled(format!("{k} "), bold(t.accent)),
                Span::styled(format!("{label}   "), t.dim()),
            ]
        };

        match self.selected_row(ctx.deck) {
            Row::Chapter(ci) => {
                let ch = &ctx.deck.chapters[ci];
                let color = t.subject(ch.meta.subject);
                let c = ctx.counts_chapter(ci);
                lines.push(Line::styled(
                    format!("{} · Chapter {}", ch.meta.subject.name(), ch.meta.number),
                    Style::new().fg(color),
                ));
                lines.push(Line::styled(
                    ch.meta.title.clone(),
                    Style::new().fg(t.text).add_modifier(Modifier::BOLD),
                ));
                lines.push(Line::styled(ch.meta.source.clone(), t.dim()));
                if let Some(note) = &ch.meta.syllabus {
                    lines.push(Line::default());
                    lines.push(Line::from(vec![
                        Span::styled("syllabus  ", t.dim()),
                        Span::styled(note.clone(), Style::new().fg(t.warn)),
                    ]));
                }
                lines.push(Line::default());
                let mut bar = vec![Span::styled("mastery  ", t.dim())];
                let w = (inner.width as usize).saturating_sub(16).min(40);
                bar.extend(ui::bar(w, c.mastery, color, t.surface_alt));
                bar.push(Span::styled(
                    format!("  {:>3.0}%", c.mastery * 100.0),
                    bold(color),
                ));
                lines.push(Line::from(bar));
                lines.push(Line::default());
                let internal = ch.cards.iter().filter(|c| !c.is_board()).count();
                lines.push(Line::from(vec![
                    Span::styled(format!("{:>4}", ch.cards.len()), bold(t.text)),
                    Span::styled(
                        if internal > 0 {
                            format!(
                                " cards ({} board, {internal} internal)    ",
                                ch.cards.len() - internal
                            )
                        } else {
                            " cards    ".to_string()
                        },
                        t.dim(),
                    ),
                    Span::styled(format!("{}", c.due), bold(t.warn)),
                    Span::styled(" due    ", t.dim()),
                    Span::styled(format!("{}", c.new), bold(t.accent)),
                    Span::styled(" new    ", t.dim()),
                    Span::styled(format!("{}", c.mature), bold(t.correct)),
                    Span::styled(" mature", t.dim()),
                ]));
                lines.push(Line::default());

                let mut by_kind: HashMap<Kind, usize> = HashMap::new();
                let mut pyq = 0;
                for card in &ch.cards {
                    *by_kind.entry(card.kind()).or_default() += 1;
                    if matches!(
                        card.origin,
                        crate::deck::Origin::Pyq | crate::deck::Origin::SamplePaper
                    ) {
                        pyq += 1;
                    }
                }
                let mut kinds = vec![Span::styled("formats  ", t.dim())];
                for k in Kind::ALL {
                    if let Some(n) = by_kind.get(&k) {
                        kinds.push(Span::styled(format!("{} ", k.label()), t.base()));
                        kinds.push(Span::styled(format!("{n}   "), t.dim()));
                    }
                }
                lines.push(Line::from(kinds));
                lines.push(Line::from(vec![
                    Span::styled("board    ", t.dim()),
                    Span::styled(format!("{pyq}"), bold(t.text)),
                    Span::styled(" CBSE sample-paper questions", t.dim()),
                ]));
                lines.push(Line::default());
                lines.push(Line::default());
                let mut keys = key("⏎", "study");
                keys.extend(key("c", "cram all"));
                keys.extend(key("b", "browse"));
                lines.push(Line::from(keys));
            }
            _ => {
                let c = ctx.counts_all();
                lines.push(Line::styled("Today", bold(t.accent)));
                lines.push(Line::default());
                lines.push(Line::from(vec![
                    Span::styled(format!("{}", c.due), bold(t.warn)),
                    Span::styled(" reviews due across all chapters", t.dim()),
                ]));
                lines.push(Line::from(vec![
                    Span::styled(format!("{}", c.new.min(ctx.new_left)), bold(t.accent)),
                    Span::styled(format!(" new cards available ({} unseen)", c.new), t.dim()),
                ]));
                lines.push(Line::default());
                let mut bar = vec![Span::styled("overall  ", t.dim())];
                let w = (inner.width as usize).saturating_sub(16).min(40);
                bar.extend(ui::bar(w, c.mastery, t.accent, t.surface_alt));
                bar.push(Span::styled(
                    format!("  {:>3.0}%", c.mastery * 100.0),
                    bold(t.accent),
                ));
                lines.push(Line::from(bar));
                lines.push(Line::default());
                lines.push(Line::styled(
                    "A mixed session interleaves subjects: due reviews first, then new cards \
                     round-robin across chapters.",
                    t.dim(),
                ));
                lines.push(Line::default());
                lines.push(Line::from(vec![
                    Span::styled("syllabus     ", t.dim()),
                    Span::styled(
                        if ctx.include_internal {
                            "board + internal"
                        } else {
                            "board exam only"
                        },
                        bold(t.text),
                    ),
                    Span::styled("   (:syllabus all|board)", t.dim()),
                ]));
                lines.push(Line::from(vec![
                    Span::styled("recall mode  ", t.dim()),
                    Span::styled(ctx.recall.label(), bold(t.text)),
                    Span::styled("   (Tab to switch)", t.dim()),
                ]));
                lines.push(Line::default());
                let mut keys = key("⏎", "study");
                keys.extend(key("s", "stats"));
                keys.extend(key("/", "browse"));
                lines.push(Line::from(keys));
            }
        }
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .style(Style::new().bg(t.surface))
            .render(inner, buf);
    }
}

impl Component for HomeComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let area = ui::pad(area, 2, 1);
        let [header, _, body] = Layout::vertical([
            Constraint::Length(6),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);
        self.render_header(header, buf, ctx);
        if body.width >= 110 {
            let [list, _, detail] = Layout::horizontal([
                Constraint::Percentage(55),
                Constraint::Length(2),
                Constraint::Min(0),
            ])
            .areas(body);
            self.render_list(list, buf, ctx);
            let detail = Rect {
                height: detail.height.min(20),
                ..detail
            };
            self.render_detail(detail, buf, ctx);
        } else {
            self.render_list(body, buf, ctx);
        }
    }

    fn hints(&self, _ctx: &AppContext) -> String {
        "j/k move  ⏎ study  a all due  c cram  b browse  s stats  Tab recall mode  : command  q quit"
            .into()
    }
}
