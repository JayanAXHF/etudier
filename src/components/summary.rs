use std::collections::HashMap;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};
use tui_big_text::{BigText, PixelSize};

use crate::action::Action;
use crate::srs::Rating;

use super::ui::{self, bold};
use super::{AppContext, Component};

/// End-of-session report: accuracy, time, rating spread, weakest topics, and missed cards.
#[derive(Debug, Default)]
pub struct SummaryComponent;

impl SummaryComponent {
    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Char('r') => Some(Action::ReviewMissed),
            KeyCode::Enter | KeyCode::Esc | KeyCode::Char('h') => Some(Action::GoHome),
            _ => None,
        }
    }
}

impl Component for SummaryComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let Some(s) = ctx.session else { return };
        let col = ui::column(ui::pad(area, 2, 1), 100);
        let [title, _, big, _, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(4),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(col);

        let acc = s.accuracy();
        let color = if acc >= 0.8 {
            t.correct
        } else if acc >= 0.5 {
            t.warn
        } else {
            t.wrong
        };
        Paragraph::new(Line::from(vec![
            Span::styled("Session complete", bold(t.accent)),
            Span::styled(
                if s.kind == crate::session::SessionKind::Cram {
                    "  ·  cram (schedule unchanged)"
                } else {
                    ""
                },
                t.dim(),
            ),
        ]))
        .render(title, buf);
        BigText::builder()
            .pixel_size(PixelSize::Quadrant)
            .style(Style::new().fg(color))
            .lines(vec![Line::from(format!("{:.0}%", acc * 100.0))])
            .build()
            .render(big, buf);

        let distinct = {
            let mut v: Vec<_> = s.answered.iter().map(|a| a.card).collect();
            v.sort_by_key(|r| (r.chapter, r.card));
            v.dedup();
            v.len()
        };
        let total_ms: i64 = s.answered.iter().map(|a| a.ms).sum();
        let mins = total_ms / 60_000;
        let secs = (total_ms / 1000) % 60;

        let mut lines = vec![Line::from(vec![
            Span::styled(format!("{distinct}"), bold(t.text)),
            Span::styled(" cards   ", t.dim()),
            Span::styled(format!("{}", s.answered.len()), bold(t.text)),
            Span::styled(" answers   ", t.dim()),
            Span::styled(format!("{mins}m {secs:02}s"), bold(t.text)),
            Span::styled("   first-try accuracy", t.dim()),
        ])];
        lines.push(Line::default());

        // Rating spread as one segmented bar.
        let mut counts: HashMap<Rating, usize> = HashMap::new();
        for a in &s.answered {
            *counts.entry(a.rating).or_default() += 1;
        }
        let width = (body.width as usize).saturating_sub(2).min(80);
        let n = s.answered.len().max(1);
        let mut spread = Vec::new();
        let mut legend = Vec::new();
        for (r, c) in [
            (Rating::Again, t.wrong),
            (Rating::Hard, t.warn),
            (Rating::Good, t.correct),
            (Rating::Easy, t.accent),
        ] {
            let k = counts.get(&r).copied().unwrap_or(0);
            let w = (k * width).div_ceil(n);
            spread.push(Span::styled("━".repeat(w), Style::new().fg(c)));
            legend.push(Span::styled(format!("{} ", r.label()), Style::new().fg(c)));
            legend.push(Span::styled(format!("{k}    "), t.dim()));
        }
        lines.push(Line::from(spread));
        lines.push(Line::from(legend));
        lines.push(Line::default());

        // Weakest topics: most first-try misses.
        let missed = s.missed();
        let mut by_topic: HashMap<(usize, String), usize> = HashMap::new();
        for r in &missed {
            *by_topic
                .entry((r.chapter, ctx.deck.get(*r).topic.clone()))
                .or_default() += 1;
        }
        let mut topics: Vec<_> = by_topic.into_iter().collect();
        topics.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.1.cmp(&b.0.1)));
        if !topics.is_empty() {
            lines.push(Line::styled("revise next", t.dim()));
            for ((ch, topic), k) in topics.iter().take(5) {
                let subject = ctx.deck.chapters[*ch].meta.subject;
                lines.push(Line::from(vec![
                    Span::styled("  ▌", Style::new().fg(t.subject(subject))),
                    Span::styled(topic.clone(), t.base()),
                    Span::styled(format!("  ·  {} missed", k), t.dim()),
                ]));
            }
            lines.push(Line::default());
            lines.push(Line::styled(
                format!("missed cards ({})", missed.len()),
                t.dim(),
            ));
            for r in missed.iter().take(8) {
                lines.push(Line::from(vec![
                    Span::styled("  ✗ ", Style::new().fg(t.wrong)),
                    Span::styled(
                        ui::truncate(ctx.deck.get(*r).headline(), width.saturating_sub(4)),
                        t.base(),
                    ),
                ]));
            }
        } else if !s.answered.is_empty() {
            lines.push(Line::styled("No misses. Clean run.", bold(t.correct)));
        }
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .render(body, buf);
    }

    fn hints(&self, ctx: &AppContext) -> String {
        let missed = ctx.session.map_or(0, |s| s.missed().len());
        if missed > 0 {
            format!("r re-drill {missed} missed  ⏎ home")
        } else {
            "⏎ home".into()
        }
    }
}
