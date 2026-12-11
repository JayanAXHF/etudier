use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::errors::Result;

/// How written-answer cards (flash, short, long, case) are recalled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecallMode {
    /// Type an answer, then compare it against the model answer and self-grade.
    #[default]
    Type,
    /// Recall in your head, flip the card, self-grade.
    Flip,
}

impl RecallMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Type => Self::Flip,
            Self::Flip => Self::Type,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Flip => "flip",
        }
    }
}

fn default_theme() -> String {
    "default".into()
}
fn default_new_per_day() -> u32 {
    30
}
fn default_session_size() -> u32 {
    40
}

/// Persisted user settings, stored as `config.toml` in the platform config dir.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub recall_mode: RecallMode,
    /// Maximum number of never-seen cards introduced per local day.
    #[serde(default = "default_new_per_day")]
    pub new_per_day: u32,
    /// Maximum number of distinct cards in one review session.
    #[serde(default = "default_session_size")]
    pub session_size: u32,
    /// Include cards outside the board-exam syllabus (periodic-test / project-only material)
    /// in study sessions and due counts. Cram and browse always show everything.
    #[serde(default)]
    pub include_internal: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            recall_mode: RecallMode::default(),
            new_per_day: default_new_per_day(),
            session_size: default_session_size(),
            include_internal: false,
        }
    }
}

impl Config {
    pub fn resolved_theme(&self, config_dir: &Path) -> crate::theme::Theme {
        crate::theme::resolve(&self.theme, config_dir).unwrap_or(crate::theme::DEFAULT)
    }

    /// Best-effort: a missing or malformed file falls back to defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|contents| toml::from_str(&contents).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let contents = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        std::fs::write(path, contents)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_fills_defaults() {
        let c: Config = toml::from_str("recall_mode = \"flip\"").unwrap();
        assert_eq!(c.recall_mode, RecallMode::Flip);
        assert_eq!(c.theme, "default");
        assert_eq!(c.new_per_day, 30);
    }
}
