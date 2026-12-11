//! Small drawing helpers shared by every screen. The visual language: no borders; panels are
//! background fills, selection and subject identity are a one-column `▌` stripe, and progress is
//! a thin `━` bar.

use ratatui::buffer::Buffer;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::deck::{AR_OPTIONS, Body, Card, Chapter};
use crate::theme::Theme;

pub fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    buf.set_style(area, Style::new().bg(bg));
}

/// A one-column accent stripe down the left edge of `area`.
pub fn stripe(buf: &mut Buffer, area: Rect, color: Color) {
    for y in area.top()..area.bottom() {
        if let Some(cell) = buf.cell_mut((area.x, y)) {
            cell.set_symbol("▌").set_fg(color);
        }
    }
}

pub fn pad(area: Rect, h: u16, v: u16) -> Rect {
    area.inner(Margin::new(h.min(area.width / 2), v.min(area.height / 2)))
}

/// Horizontally centred column at most `max_width` wide.
pub fn column(area: Rect, max_width: u16) -> Rect {
    let w = area.width.min(max_width);
    Rect {
        x: area.x + (area.width - w) / 2,
        width: w,
        ..area
    }
}

/// A thin progress bar: filled `━` in `color`, the rest a faint `─`.
pub fn bar(width: usize, frac: f64, color: Color, empty: Color) -> Vec<Span<'static>> {
    let frac = frac.clamp(0.0, 1.0);
    let filled = (frac * width as f64).round() as usize;
    let mut spans = vec![Span::styled("━".repeat(filled), Style::new().fg(color))];
    if filled < width {
        spans.push(Span::styled(
            "─".repeat(width - filled),
            Style::new().fg(empty),
        ));
    }
    spans
}

pub fn truncate(s: &str, width: usize) -> String {
    if s.chars().count() <= width {
        return s.to_string();
    }
    let mut out: String = s.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn letter(i: usize) -> char {
    (b'a' + i as u8) as char
}

pub fn bold(color: Color) -> Style {
    Style::new().fg(color).add_modifier(Modifier::BOLD)
}

/// Turns multi-paragraph answer text into lines, preserving blank lines between paragraphs and
/// rendering `- ` bullets with a coloured dot.
pub fn prose(text: &str, style: Style, bullet: Color) -> Vec<Line<'static>> {
    text.trim()
        .lines()
        .map(|l| {
            let t = l.trim_end();
            if let Some(rest) = t.trim_start().strip_prefix("- ") {
                Line::from(vec![
                    Span::styled("  • ", Style::new().fg(bullet)),
                    Span::styled(rest.to_string(), style),
                ])
            } else {
                Line::styled(t.to_string(), style)
            }
        })
        .collect()
}

pub fn breadcrumb(chapter: &Chapter, card: &Card, theme: &Theme) -> Line<'static> {
    let subject = chapter.meta.subject;
    let sep = Span::styled("  ·  ", theme.dim());
    let mut spans = vec![
        Span::styled(subject.name().to_string(), bold(theme.subject(subject))),
        Span::styled(" › ", theme.dim()),
        Span::styled(chapter.meta.title.clone(), theme.base()),
        sep.clone(),
        Span::styled(
            card.kind().label().to_string(),
            Style::new().fg(theme.accent),
        ),
        sep.clone(),
        Span::styled(card.origin.label().to_string(), theme.dim()),
    ];
    if !card.is_board() {
        spans.push(sep.clone());
        spans.push(Span::styled(
            "internal assessment only".to_string(),
            Style::new().fg(theme.warn),
        ));
    }
    if card.marks > 1 {
        spans.push(sep);
        spans.push(Span::styled(format!("{} marks", card.marks), theme.dim()));
    }
    Line::from(spans)
}

/// The whole card, question and answer, as static lines (browse preview).
pub fn card_lines(card: &Card, theme: &Theme) -> Vec<Line<'static>> {
    let q = Style::new().fg(theme.text).add_modifier(Modifier::BOLD);
    let a = theme.base();
    let label = |s: &str| Line::styled(s.to_string(), theme.dim());
    let mut out = Vec::new();
    match &card.body {
        Body::Flash { prompt, answer } => {
            out.push(Line::styled(prompt.clone(), q));
            out.push(Line::default());
            out.extend(prose(answer, a, theme.accent));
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
            out.push(Line::styled(prompt.clone(), q));
            out.push(Line::default());
            out.extend(prose(answer, a, theme.accent));
            out.push(Line::default());
            out.push(label("key points"));
            for p in points {
                out.push(Line::from(vec![
                    Span::styled("  ◆ ", Style::new().fg(theme.accent)),
                    Span::styled(p.clone(), a),
                ]));
            }
        }
        Body::Mcq {
            prompt,
            options,
            correct,
        } => {
            out.push(Line::styled(prompt.clone(), q));
            out.push(Line::default());
            for (i, o) in options.iter().enumerate() {
                let right = letter(i) == *correct;
                let style = if right { bold(theme.correct) } else { a };
                out.push(Line::styled(format!("  {}  {o}", letter(i)), style));
            }
        }
        Body::Ar {
            assertion,
            reason,
            correct,
        } => {
            out.push(Line::from(vec![
                Span::styled("A  ", bold(theme.accent)),
                Span::styled(assertion.clone(), q),
            ]));
            out.push(Line::from(vec![
                Span::styled("R  ", bold(theme.accent)),
                Span::styled(reason.clone(), q),
            ]));
            out.push(Line::default());
            let i = (*correct as u8).saturating_sub(b'a') as usize;
            out.push(Line::styled(
                format!("  {correct}  {}", AR_OPTIONS.get(i).unwrap_or(&"?")),
                bold(theme.correct),
            ));
        }
        Body::Case {
            title,
            passage,
            sub,
        } => {
            if let Some(t) = title {
                out.push(Line::styled(t.clone(), q));
            }
            out.extend(prose(
                passage,
                Style::new().fg(theme.muted).add_modifier(Modifier::ITALIC),
                theme.accent,
            ));
            for (i, s) in sub.iter().enumerate() {
                out.push(Line::default());
                out.push(Line::styled(format!("{}. {}", i + 1, s.prompt), q));
                out.extend(prose(&s.answer, a, theme.accent));
            }
        }
        Body::Chrono { prompt, items } => {
            out.push(Line::styled(prompt.clone(), q));
            out.push(Line::default());
            for (i, it) in items.iter().enumerate() {
                out.push(Line::styled(format!("  {}. {it}", i + 1), a));
            }
        }
        Body::Match { prompt, pairs } => {
            out.push(Line::styled(prompt.clone(), q));
            out.push(Line::default());
            for [l, r] in pairs {
                out.push(Line::from(vec![
                    Span::styled(format!("  {l}"), a),
                    Span::styled("  →  ", Style::new().fg(theme.accent)),
                    Span::styled(r.clone(), a),
                ]));
            }
        }
    }
    if let Some(e) = &card.explain {
        out.push(Line::default());
        out.push(label("why"));
        out.extend(prose(e, theme.dim(), theme.accent));
    }
    out.push(Line::default());
    out.push(Line::styled(
        format!("{}  ·  {}", card.reference, card.id),
        theme.dim(),
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_adds_ellipsis() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
    }

    #[test]
    fn bar_has_requested_width() {
        let spans = bar(10, 0.33, Color::Red, Color::Gray);
        let w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        assert_eq!(w, 10);
    }
}
