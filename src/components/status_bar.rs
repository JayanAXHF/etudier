use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::action::Mode;

use super::{AppContext, Component};

/// Bottom row: a coloured mode pill, the active screen's hints, and the recall mode on the right.
/// `App` passes the hints in, since they come from whichever screen is active.
#[derive(Debug, Default)]
pub struct StatusBar {
    pub hints: String,
}

impl Component for StatusBar {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        let label = match ctx.mode {
            Mode::Home => "HOME",
            Mode::Review => "REVIEW",
            Mode::Summary => "DONE",
            Mode::Browse => "BROWSE",
            Mode::Stats => "STATS",
            Mode::CommandLine => "COMMAND",
        };
        let right = format!("{} mode ", ctx.recall.label());
        let [left_area, right_area] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(right.chars().count() as u16 + 1),
        ])
        .areas(area);
        let line = Line::from(vec![
            Span::styled(
                format!(" {label} "),
                Style::new()
                    .bg(t.accent)
                    .fg(t.surface)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::styled(self.hints.clone(), t.dim()),
        ]);
        Paragraph::new(line).render(left_area, buf);
        Paragraph::new(Span::styled(right, t.dim())).render(right_area, buf);
    }
}
