use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::action::Action;

use super::{AppContext, Component};

const HISTORY_CAP: usize = 200;

/// The `:command` input, drawn over the status bar row while active. Same editing model as
/// portside's command line: char-indexed cursor, Up/Down history.
#[derive(Debug, Default)]
pub struct CommandLineComponent {
    history: Vec<String>,
    history_index: usize,
    buffer: String,
    cursor: usize,
    origin: (u16, u16),
}

impl CommandLineComponent {
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.cursor = 0;
        self.history_index = 0;
    }

    fn byte_index(&self) -> usize {
        self.buffer
            .char_indices()
            .nth(self.cursor)
            .map_or(self.buffer.len(), |(i, _)| i)
    }

    fn recall(&mut self) {
        if self.history_index == 0 {
            self.buffer.clear();
        } else {
            self.buffer = self.history[self.history.len() - self.history_index].clone();
        }
        self.cursor = self.buffer.chars().count();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Char(c) => {
                let i = self.byte_index();
                self.buffer.insert(i, c);
                self.cursor += 1;
            }
            KeyCode::Backspace => {
                if self.cursor == 0 {
                    if self.buffer.is_empty() {
                        return Some(Action::ExitCommandMode);
                    }
                } else {
                    self.cursor -= 1;
                    let i = self.byte_index();
                    self.buffer.remove(i);
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.buffer.chars().count()),
            KeyCode::Up if self.history_index < self.history.len() => {
                self.history_index += 1;
                self.recall();
            }
            KeyCode::Down if self.history_index > 0 => {
                self.history_index -= 1;
                self.recall();
            }
            KeyCode::Enter => {
                let text = self.buffer.trim().to_string();
                if !text.is_empty() {
                    self.history.push(text.clone());
                    if self.history.len() > HISTORY_CAP {
                        self.history.remove(0);
                    }
                }
                self.reset();
                return Some(Action::SubmitCommand(text));
            }
            KeyCode::Esc => {
                self.reset();
                return Some(Action::ExitCommandMode);
            }
            _ => {}
        }
        None
    }
}

impl Component for CommandLineComponent {
    fn render(&mut self, area: Rect, buf: &mut Buffer, ctx: &AppContext) {
        let t = ctx.theme;
        buf.set_style(area, Style::new().bg(t.surface_alt));
        self.origin = (area.x, area.y);
        Paragraph::new(Line::from(vec![
            Span::styled(" :", Style::new().fg(t.accent)),
            Span::styled(self.buffer.clone(), t.base()),
        ]))
        .render(area, buf);
    }

    fn cursor(&self) -> Option<(u16, u16)> {
        Some((self.origin.0 + 2 + self.cursor as u16, self.origin.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn submit_and_history() {
        let mut c = CommandLineComponent::default();
        for ch in "stats".chars() {
            c.handle_key(key(KeyCode::Char(ch)));
        }
        let a = c.handle_key(key(KeyCode::Enter));
        assert!(matches!(a, Some(Action::SubmitCommand(s)) if s == "stats"));
        c.handle_key(key(KeyCode::Up));
        assert_eq!(c.buffer, "stats");
        c.handle_key(key(KeyCode::Down));
        assert_eq!(c.buffer, "");
    }

    #[test]
    fn backspace_on_empty_exits() {
        let mut c = CommandLineComponent::default();
        assert!(matches!(
            c.handle_key(key(KeyCode::Backspace)),
            Some(Action::ExitCommandMode)
        ));
    }
}
