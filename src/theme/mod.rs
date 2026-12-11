mod builtin;

use ratatui::style::{Color, Modifier, Style};
use serde::{Deserialize, Serialize};

pub use builtin::{DEFAULT, NAMES};

use crate::deck::Subject;

/// A palette applied across every component. The UI draws no box borders: structure comes from
/// the `surface` fills, whitespace, and thin accent stripes, so these few colours carry the
/// whole look.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Theme {
    /// Whole-screen background. `Color::Reset` keeps the terminal's own background.
    pub background: Color,
    /// Fill for raised panels (the card, the detail pane).
    pub surface: Color,
    /// A second, subtler fill (selected rows, inputs, the status bar).
    pub surface_alt: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub correct: Color,
    pub wrong: Color,
    pub warn: Color,
    pub history: Color,
    pub geography: Color,
    pub polsc: Color,
    /// Added after the first release; older theme files fall back to the default rose.
    #[serde(default = "default_economics")]
    pub economics: Color,
    pub heat_ramp: [Color; 5],
}

impl Theme {
    pub fn subject(&self, subject: Subject) -> Color {
        match subject {
            Subject::History => self.history,
            Subject::Geography => self.geography,
            Subject::Polsc => self.polsc,
            Subject::Economics => self.economics,
        }
    }

    pub fn heat(&self, level: u8) -> Color {
        self.heat_ramp[(level as usize).min(self.heat_ramp.len() - 1)]
    }

    pub fn base(&self) -> Style {
        Style::new().fg(self.text)
    }

    pub fn dim(&self) -> Style {
        Style::new().fg(self.muted)
    }

    pub fn heading(&self) -> Style {
        Style::new().fg(self.accent).add_modifier(Modifier::BOLD)
    }

    pub fn on_surface(&self) -> Style {
        Style::new().bg(self.surface).fg(self.text)
    }
}

fn default_economics() -> Color {
    DEFAULT.economics
}

/// Built-ins first, then `<config_dir>/themes/<name>.toml`.
pub fn resolve(name: &str, config_dir: &std::path::Path) -> Option<Theme> {
    builtin::by_name(name).or_else(|| load_user_theme(config_dir, name))
}

fn load_user_theme(config_dir: &std::path::Path, name: &str) -> Option<Theme> {
    let path = config_dir.join("themes").join(format!("{name}.toml"));
    let contents = std::fs::read_to_string(path).ok()?;
    toml::from_str(&contents).ok()
}

pub fn available_names(config_dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = NAMES.iter().map(|s| s.to_string()).collect();
    if let Ok(entries) = std::fs::read_dir(config_dir.join("themes")) {
        for entry in entries.flatten() {
            if let Some(stem) = entry.path().file_stem().and_then(|s| s.to_str()) {
                names.push(stem.to_string());
            }
        }
    }
    names
}

/// Writes a starter `<config_dir>/themes/<name>.toml` copied from `DEFAULT`. Never clobbers.
pub fn scaffold(config_dir: &std::path::Path, name: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = config_dir.join("themes");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{name}.toml"));
    if path.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("{} already exists", path.display()),
        ));
    }
    let contents = toml::to_string_pretty(&DEFAULT)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    std::fs::write(&path, contents)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_clamps() {
        assert_eq!(DEFAULT.heat(200), DEFAULT.heat_ramp[4]);
    }

    #[test]
    fn scaffold_round_trips_and_refuses_overwrite() {
        let dir = std::env::temp_dir().join(format!("etudier-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        scaffold(&dir, "mine").unwrap();
        assert!(resolve("mine", &dir).is_some());
        assert!(scaffold(&dir, "mine").is_err());
        assert!(available_names(&dir).contains(&"mine".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
