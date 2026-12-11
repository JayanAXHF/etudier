use std::collections::{HashMap, HashSet};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use time::{Date, Duration as TimeDuration};

use crate::action::Action;
use crate::clock;
use crate::db::ReviewRecord;
use crate::deck::Subject;
use crate::srs::{Phase, Rating};

use super::ui::{self, bold};
use super::{AppContext, Component};

/// Consecutive local days with at least one review, ending today (or yesterday, so a streak
/// isn't shown as broken before today's session).
pub fn streak(days: &HashSet<Date>, today: Date) -> u32 {
    let mut d = if days.contains(&today) {
        today
    } else {
        match today.previous_day() {
            Some(y) if days.contains(&y) => y,
            _ => return 0,
        }
    };
    let mut n = 0;
    while days.contains(&d) {
        n += 1;
        match d.previous_day() {
            Some(p) => d = p,
            None => break,
        }
    }
    n
}

/// Review heatmap, retention, and per-chapter progress.
#[derive(Debug, Default)]
pub struct StatsComponent {
    reviews: Vec<ReviewRecord>,
    scroll: usize,
}

impl StatsComponent {
    pub fn set_data(&mut self, reviews: Vec<ReviewRecord>) {
        self.reviews = reviews;
        self.scroll = 0;
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('h') => return Some(Action::GoHome),
            KeyCode::Char('j') | KeyCode::Down => self.scroll += 1,
            KeyCode::Char('k') | KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            _ => {}
        }
        None
    }

    fn render_heatmap(&self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let mut per_day: HashMap<Date, usize> = HashMap::new();
        for r in &self.reviews {
            *per_day.entry(clock::local_date(r.ts)).or_default() += 1;
        }
        let today = clock::local_date(ctx.now);
        let weeks = ((area.width as usize).saturating_sub(6) / 2).clamp(1, 53);
        // Align columns to weeks starting Monday.
        let monday = today - TimeDuration::days(today.weekday().number_days_from_monday() as i64);
        let start = monday - TimeDuration::weeks(weeks as i64 - 1);
        let max = per_day.values().copied().max().unwrap_or(1).max(1);
        let labels = ["Mon", "", "Wed", "", "Fri", "", "Sun"];
        for (row, label) in labels.iter().enumerate().take(area.height as usize) {
            let mut spans = vec![Span::styled(format!("{label:<4}  "), t.dim())];
            for w in 0..weeks {
                let d = start + TimeDuration::days((w * 7 + row) as i64);
                if d > today {
                    spans.push(Span::raw("  "));
                    continue;
                }
                let n = per_day.get(&d).copied().unwrap_or(0);
                let level = if n == 0 {
                    0
                } else {
                    1 + (n * 3).div_ceil(max).min(3)
                } as u8;
                spans.push(Span::styled("■ ", Style::new().fg(t.heat(level))));
            }
            Paragraph::new(Line::from(spans))
                .render(Rect::new(area.x, area.y + row as u16, area.width, 1), buf);
        }
    }
}

impl Component for StatsComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let col = ui::column(ui::pad(area, 2, 1), 120);
        let [title, _, summary, _, heat, _, table] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(7),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(col);

        Paragraph::new(Line::styled("Progress", bold(t.accent))).render(title, buf);

        let month_ago = ctx.now - 30 * 86_400;
        let recent: Vec<_> = self.reviews.iter().filter(|r| r.ts >= month_ago).collect();
        let retention = if recent.is_empty() {
            0.0
        } else {
            recent.iter().filter(|r| r.rating != Rating::Again).count() as f64 / recent.len() as f64
        };
        let avg_secs = if recent.is_empty() {
            0
        } else {
            recent.iter().map(|r| r.ms_taken).sum::<i64>() / recent.len() as i64 / 1000
        };
        let (mut mature, mut young, mut new) = (0, 0, 0);
        for r in ctx.deck.all_refs() {
            match ctx.states.get(&ctx.deck.get(r).id) {
                None => new += 1,
                Some(s) if s.is_mature() => mature += 1,
                Some(_) => young += 1,
            }
        }
        let sep = Span::styled("    ", t.dim());
        Paragraph::new(Line::from(vec![
            Span::styled(format!("{}d", ctx.streak), bold(t.history)),
            Span::styled(" streak", t.dim()),
            sep.clone(),
            Span::styled(format!("{:.0}%", retention * 100.0), bold(t.correct)),
            Span::styled(" retention (30d)", t.dim()),
            sep.clone(),
            Span::styled(format!("{}", recent.len()), bold(t.text)),
            Span::styled(" reviews (30d)", t.dim()),
            sep.clone(),
            Span::styled(format!("{avg_secs}s"), bold(t.text)),
            Span::styled(" per card", t.dim()),
            sep,
            Span::styled(format!("{mature}"), bold(t.correct)),
            Span::styled(" mature  ", t.dim()),
            Span::styled(format!("{young}"), bold(t.warn)),
            Span::styled(" learning  ", t.dim()),
            Span::styled(format!("{new}"), bold(t.muted)),
            Span::styled(" new", t.dim()),
        ]))
        .render(summary, buf);

        self.render_heatmap(heat, buf, ctx);

        // Per-chapter: mastery bar, 30-day retention, maturity split.
        let mut per_chapter: HashMap<usize, (usize, usize)> = HashMap::new();
        for r in &recent {
            if let Some(cr) = ctx.deck.lookup(&r.card_id) {
                let e = per_chapter.entry(cr.chapter).or_default();
                e.1 += 1;
                if r.rating != Rating::Again {
                    e.0 += 1;
                }
            }
        }
        let mut lines = Vec::new();
        let title_w = 34usize;
        for subject in Subject::ALL {
            let color = t.subject(subject);
            let chapters: Vec<_> = ctx
                .deck
                .chapters
                .iter()
                .enumerate()
                .filter(|(_, c)| c.meta.subject == subject)
                .collect();
            if chapters.is_empty() {
                continue;
            }
            lines.push(Line::styled(subject.name().to_uppercase(), bold(color)));
            for (ci, ch) in chapters {
                let c = ctx.counts_chapter(ci);
                let learning = ctx
                    .deck
                    .refs_in(ci)
                    .filter(|r| {
                        ctx.states
                            .get(&ctx.deck.get(*r).id)
                            .is_some_and(|s| s.phase != Phase::New && !s.is_mature())
                    })
                    .count();
                let ret = per_chapter
                    .get(&ci)
                    .map(|(ok, n)| format!("{:>3.0}%", *ok as f64 * 100.0 / *n as f64))
                    .unwrap_or_else(|| "   –".into());
                let mut spans = vec![
                    Span::styled(format!("  {:>2}  ", ch.meta.number), t.dim()),
                    Span::styled(
                        format!("{:<title_w$}", ui::truncate(&ch.meta.title, title_w)),
                        t.base(),
                    ),
                    Span::raw("  "),
                ];
                spans.extend(ui::bar(16, c.mastery, color, t.surface_alt));
                spans.push(Span::styled(format!("  {ret}"), t.base()));
                spans.push(Span::styled(" kept   ", t.dim()));
                spans.push(Span::styled(
                    format!("{:>3}", c.mature),
                    Style::new().fg(t.correct),
                ));
                spans.push(Span::styled(
                    format!(" {:>3}", learning),
                    Style::new().fg(t.warn),
                ));
                spans.push(Span::styled(format!(" {:>3}", c.new), t.dim()));
                lines.push(Line::from(spans));
            }
            lines.push(Line::default());
        }
        let max_scroll = lines.len().saturating_sub(table.height as usize);
        self.scroll = self.scroll.min(max_scroll);
        Paragraph::new(lines)
            .scroll((self.scroll as u16, 0))
            .render(table, buf);
    }

    fn hints(&self, _ctx: &AppContext) -> String {
        "j/k scroll  Esc home".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn streak_counts_back_from_today_or_yesterday() {
        let today = date!(2026 - 12 - 10);
        let days: HashSet<Date> = [
            date!(2026 - 12 - 9),
            date!(2026 - 12 - 8),
            date!(2026 - 12 - 6),
        ]
        .into_iter()
        .collect();
        assert_eq!(streak(&days, today), 2);
        let mut with_today = days.clone();
        with_today.insert(today);
        assert_eq!(streak(&with_today, today), 3);
        assert_eq!(streak(&HashSet::new(), today), 0);
    }
}
