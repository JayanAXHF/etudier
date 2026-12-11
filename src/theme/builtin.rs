use ratatui::style::Color;

use super::Theme;

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Dark slate surfaces; amber History, teal Geography, violet Political Science, rose Economics.
pub const DEFAULT: Theme = Theme {
    background: Color::Reset,
    surface: rgb(0x1e2230),
    surface_alt: rgb(0x272c3c),
    text: rgb(0xdfe3ee),
    muted: rgb(0x7c849a),
    accent: rgb(0x8fb4ff),
    correct: rgb(0x8ad6a0),
    wrong: rgb(0xf38ba8),
    warn: rgb(0xf5c27a),
    history: rgb(0xf0b45a),
    geography: rgb(0x5fd4c4),
    polsc: rgb(0xb79cff),
    economics: rgb(0xf28fad),
    heat_ramp: [
        rgb(0x272c3c),
        rgb(0x2f4a5e),
        rgb(0x3f6f8c),
        rgb(0x5e98c0),
        rgb(0x8fc4ff),
    ],
};

/// A warm light theme for daytime study.
pub const PAPER: Theme = Theme {
    background: rgb(0xf6f1e7),
    surface: rgb(0xebe3d3),
    surface_alt: rgb(0xe2d8c4),
    text: rgb(0x2e2a24),
    muted: rgb(0x8a8173),
    accent: rgb(0x2f5d9e),
    correct: rgb(0x3d7a4f),
    wrong: rgb(0xb3404a),
    warn: rgb(0xa6731c),
    history: rgb(0xb5651d),
    geography: rgb(0x1f7a70),
    polsc: rgb(0x6b4fb3),
    economics: rgb(0xa8345f),
    heat_ramp: [
        rgb(0xe2d8c4),
        rgb(0xc9d8c0),
        rgb(0x9cc2a0),
        rgb(0x5e9a70),
        rgb(0x2f6e45),
    ],
};

/// Muted dusk tones in the spirit of rosé-pine.
pub const ROSE: Theme = Theme {
    background: rgb(0x191724),
    surface: rgb(0x1f1d2e),
    surface_alt: rgb(0x26233a),
    text: rgb(0xe0def4),
    muted: rgb(0x6e6a86),
    accent: rgb(0xc4a7e7),
    correct: rgb(0x9ccfd8),
    wrong: rgb(0xeb6f92),
    warn: rgb(0xf6c177),
    history: rgb(0xf6c177),
    geography: rgb(0x9ccfd8),
    polsc: rgb(0xebbcba),
    economics: rgb(0x31748f),
    heat_ramp: [
        rgb(0x26233a),
        rgb(0x403d52),
        rgb(0x6e5a8a),
        rgb(0x9d7fc4),
        rgb(0xc4a7e7),
    ],
};

/// Greyscale for limited terminals.
pub const MONO: Theme = Theme {
    background: Color::Reset,
    surface: Color::Black,
    surface_alt: Color::DarkGray,
    text: Color::White,
    muted: Color::Gray,
    accent: Color::White,
    correct: Color::White,
    wrong: Color::Gray,
    warn: Color::White,
    history: Color::White,
    geography: Color::White,
    polsc: Color::White,
    economics: Color::White,
    heat_ramp: [
        Color::Black,
        Color::DarkGray,
        Color::Gray,
        Color::White,
        Color::White,
    ],
};

pub const NAMES: &[&str] = &["default", "paper", "rose", "mono"];

pub fn by_name(name: &str) -> Option<Theme> {
    match name {
        "default" => Some(DEFAULT),
        "paper" => Some(PAPER),
        "rose" => Some(ROSE),
        "mono" => Some(MONO),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_resolves() {
        for name in NAMES {
            assert!(by_name(name).is_some());
        }
        assert!(by_name("nope").is_none());
    }
}
