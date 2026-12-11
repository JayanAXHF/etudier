//! The question bank: chapter files (`content/<subject>/<nn>-<slug>.toml`) parsed into typed
//! cards. Files are embedded at build time (see `build.rs`); `<config_dir>/decks/*.toml` can add
//! chapters or replace an embedded one with the same subject and number.

mod validate;

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use validate::validate;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    History,
    Geography,
    Polsc,
    Economics,
}

impl Subject {
    pub const ALL: [Subject; 4] = [
        Subject::History,
        Subject::Geography,
        Subject::Polsc,
        Subject::Economics,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::History => "History",
            Self::Geography => "Geography",
            Self::Polsc => "Political Science",
            Self::Economics => "Economics",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::History => "hist",
            Self::Geography => "geo",
            Self::Polsc => "pol",
            Self::Economics => "eco",
        }
    }

    pub fn book(self) -> &'static str {
        match self {
            Self::History => "India and the Contemporary World II",
            Self::Geography => "Contemporary India II",
            Self::Polsc => "Democratic Politics II",
            Self::Economics => "Understanding Economic Development",
        }
    }

    /// Lenient parser for commands: `h`, `hist`, `history`, `g`, `geo`, `p`, `pol`, `civics`...
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "h" | "hist" | "history" => Some(Self::History),
            "g" | "geo" | "geog" | "geography" => Some(Self::Geography),
            "p" | "pol" | "polsc" | "polity" | "civics" | "political" | "dp" => Some(Self::Polsc),
            "e" | "eco" | "econ" | "economics" => Some(Self::Economics),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    NcertExercise,
    Pyq,
    SamplePaper,
    Exemplar,
    Novel,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Self::NcertExercise => "NCERT",
            Self::Pyq => "PYQ",
            Self::SamplePaper => "Sample paper",
            Self::Exemplar => "Exemplar",
            Self::Novel => "Original",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ncert" | "ncert-exercise" | "exercise" => Some(Self::NcertExercise),
            "pyq" | "board" => Some(Self::Pyq),
            "sample" | "sample-paper" | "sqp" => Some(Self::SamplePaper),
            "exemplar" => Some(Self::Exemplar),
            "novel" | "original" => Some(Self::Novel),
            _ => None,
        }
    }
}

/// Whether a card's content is examined in the CBSE board exam, per the rationalised
/// curriculum (cbseacademic.nic.in, Secondary Social Science 2025-26). `Internal` covers
/// material assessed only through periodic tests or the internally-marked interdisciplinary
/// project (e.g. The Age of Industrialisation; Global World subtopics 2–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Assessment {
    #[default]
    Board,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Flash,
    Short,
    Long,
    Mcq,
    Ar,
    Case,
    Chrono,
    Match,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Flash,
        Kind::Short,
        Kind::Long,
        Kind::Mcq,
        Kind::Ar,
        Kind::Case,
        Kind::Chrono,
        Kind::Match,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flash => "flash",
            Self::Short => "short",
            Self::Long => "long",
            Self::Mcq => "mcq",
            Self::Ar => "a/r",
            Self::Case => "case",
            Self::Chrono => "order",
            Self::Match => "match",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "flash" | "card" => Some(Self::Flash),
            "short" | "sa" => Some(Self::Short),
            "long" | "la" => Some(Self::Long),
            "mcq" => Some(Self::Mcq),
            "ar" | "a/r" | "assertion" => Some(Self::Ar),
            "case" | "source" => Some(Self::Case),
            "chrono" | "order" => Some(Self::Chrono),
            "match" => Some(Self::Match),
            _ => None,
        }
    }

    /// Kinds whose correctness the app decides itself, instead of the learner self-grading.
    pub fn auto_graded(self) -> bool {
        matches!(self, Self::Mcq | Self::Ar | Self::Chrono | Self::Match)
    }
}

/// The four standard CBSE Assertion–Reason options, in order a–d.
pub const AR_OPTIONS: [&str; 4] = [
    "Both A and R are true, and R is the correct explanation of A.",
    "Both A and R are true, but R is not the correct explanation of A.",
    "A is true, but R is false.",
    "A is false, but R is true.",
];

#[derive(Debug, Clone, Deserialize)]
pub struct SubQuestion {
    pub prompt: String,
    pub answer: String,
    #[serde(default)]
    pub points: Vec<String>,
    #[serde(default = "one")]
    pub marks: u8,
}

fn one() -> u8 {
    1
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    Flash {
        prompt: String,
        answer: String,
    },
    Short {
        prompt: String,
        answer: String,
        points: Vec<String>,
    },
    Long {
        prompt: String,
        answer: String,
        points: Vec<String>,
    },
    Mcq {
        prompt: String,
        options: Vec<String>,
        /// Letter of the correct option, `a`–`d`.
        correct: char,
    },
    Ar {
        assertion: String,
        reason: String,
        /// Letter of the correct standard option (see `AR_OPTIONS`), `a`–`d`.
        correct: char,
    },
    Case {
        #[serde(default)]
        title: Option<String>,
        passage: String,
        sub: Vec<SubQuestion>,
    },
    Chrono {
        prompt: String,
        /// Items in the correct (earliest-first) order; shuffled when shown.
        items: Vec<String>,
    },
    Match {
        prompt: String,
        pairs: Vec<[String; 2]>,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Card {
    pub id: String,
    pub topic: String,
    pub origin: Origin,
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default = "one")]
    pub marks: u8,
    #[serde(default)]
    pub explain: Option<String>,
    #[serde(default)]
    pub assessment: Assessment,
    #[serde(flatten)]
    pub body: Body,
}

impl Card {
    pub fn is_board(&self) -> bool {
        self.assessment == Assessment::Board
    }

    pub fn kind(&self) -> Kind {
        match self.body {
            Body::Flash { .. } => Kind::Flash,
            Body::Short { .. } => Kind::Short,
            Body::Long { .. } => Kind::Long,
            Body::Mcq { .. } => Kind::Mcq,
            Body::Ar { .. } => Kind::Ar,
            Body::Case { .. } => Kind::Case,
            Body::Chrono { .. } => Kind::Chrono,
            Body::Match { .. } => Kind::Match,
        }
    }

    /// One-line summary of what the card asks, for lists and search.
    pub fn headline(&self) -> &str {
        match &self.body {
            Body::Flash { prompt, .. }
            | Body::Short { prompt, .. }
            | Body::Long { prompt, .. }
            | Body::Mcq { prompt, .. }
            | Body::Chrono { prompt, .. }
            | Body::Match { prompt, .. } => prompt,
            Body::Ar { assertion, .. } => assertion,
            Body::Case { title, passage, .. } => title.as_deref().unwrap_or(passage),
        }
    }

    /// All the text on the card, lowercased, for substring search.
    pub fn haystack(&self) -> String {
        let mut s = format!("{} {} {} ", self.id, self.topic, self.reference);
        match &self.body {
            Body::Flash { prompt, answer } => s += &format!("{prompt} {answer}"),
            Body::Short {
                prompt,
                answer,
                points,
            }
            | Body::Long {
                prompt,
                answer,
                points,
            } => s += &format!("{prompt} {answer} {}", points.join(" ")),
            Body::Mcq {
                prompt, options, ..
            } => s += &format!("{prompt} {}", options.join(" ")),
            Body::Ar {
                assertion, reason, ..
            } => s += &format!("{assertion} {reason}"),
            Body::Case {
                title,
                passage,
                sub,
            } => {
                s += &format!("{} {passage} ", title.as_deref().unwrap_or(""));
                for q in sub {
                    s += &format!("{} {} ", q.prompt, q.answer);
                }
            }
            Body::Chrono { prompt, items } => s += &format!("{prompt} {}", items.join(" ")),
            Body::Match { prompt, pairs } => {
                s += prompt;
                for [l, r] in pairs {
                    s += &format!(" {l} {r}");
                }
            }
        }
        s.to_lowercase()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChapterMeta {
    pub subject: Subject,
    pub number: u8,
    pub title: String,
    /// Where the chapter's text came from, e.g. `NCERT jess302.pdf`.
    pub source: String,
    /// How the CBSE rationalised syllabus treats this chapter, shown on the home screen.
    #[serde(default)]
    pub syllabus: Option<String>,
    /// Default assessment for every card in the file (a card's own field wins when it is
    /// `internal`).
    #[serde(default)]
    pub assessment: Assessment,
}

#[derive(Debug, Clone, Deserialize)]
struct ChapterFile {
    chapter: ChapterMeta,
    #[serde(default)]
    card: Vec<Card>,
}

#[derive(Debug, Clone)]
pub struct Chapter {
    pub meta: ChapterMeta,
    pub cards: Vec<Card>,
    /// Where it was loaded from, for error messages.
    pub origin_path: String,
}

impl Chapter {
    pub fn key(&self) -> (Subject, u8) {
        (self.meta.subject, self.meta.number)
    }
}

/// Address of a card inside a `Deck`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardRef {
    pub chapter: usize,
    pub card: usize,
}

#[derive(Debug, Default)]
pub struct Deck {
    pub chapters: Vec<Chapter>,
    index: HashMap<String, CardRef>,
}

impl Deck {
    /// Parses chapter files from `(name, contents)` pairs. A later file with the same
    /// subject+number replaces an earlier one. Parse failures are collected, not fatal, so one
    /// bad user deck doesn't hide the rest; the caller decides what to do with them.
    pub fn from_sources<'a>(
        sources: impl IntoIterator<Item = (String, &'a str)>,
    ) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut chapters: Vec<Chapter> = Vec::new();
        for (name, text) in sources {
            match toml::from_str::<ChapterFile>(text) {
                Ok(mut file) => {
                    if file.chapter.assessment == Assessment::Internal {
                        for c in &mut file.card {
                            c.assessment = Assessment::Internal;
                        }
                    }
                    let chapter = Chapter {
                        meta: file.chapter,
                        cards: file.card,
                        origin_path: name,
                    };
                    if let Some(existing) = chapters.iter_mut().find(|c| c.key() == chapter.key()) {
                        *existing = chapter;
                    } else {
                        chapters.push(chapter);
                    }
                }
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        }
        chapters.sort_by_key(|c| c.key());

        let mut index = HashMap::new();
        for (ci, chapter) in chapters.iter().enumerate() {
            for (ki, card) in chapter.cards.iter().enumerate() {
                if index
                    .insert(
                        card.id.clone(),
                        CardRef {
                            chapter: ci,
                            card: ki,
                        },
                    )
                    .is_some()
                {
                    errors.push(format!(
                        "{}: duplicate card id {}",
                        chapter.origin_path, card.id
                    ));
                }
            }
        }
        (Self { chapters, index }, errors)
    }

    /// Embedded content plus any `<config_dir>/decks/*.toml`.
    pub fn load(config_dir: Option<&Path>) -> (Self, Vec<String>) {
        let mut owned: Vec<(String, String)> = Vec::new();
        if let Some(dir) = config_dir
            && let Ok(entries) = std::fs::read_dir(dir.join("decks"))
        {
            let mut paths: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    owned.push((p.display().to_string(), text));
                }
            }
        }
        let sources = embedded::EMBEDDED
            .iter()
            .map(|(name, text)| (format!("content/{name}"), *text))
            .chain(owned.iter().map(|(n, t)| (n.clone(), t.as_str())));
        Self::from_sources(sources)
    }

    pub fn embedded() -> (Self, Vec<String>) {
        Self::load(None)
    }

    pub fn get(&self, r: CardRef) -> &Card {
        &self.chapters[r.chapter].cards[r.card]
    }

    pub fn chapter_of(&self, r: CardRef) -> &Chapter {
        &self.chapters[r.chapter]
    }

    pub fn lookup(&self, id: &str) -> Option<CardRef> {
        self.index.get(id).copied()
    }

    pub fn find_chapter(&self, subject: Subject, number: u8) -> Option<usize> {
        self.chapters
            .iter()
            .position(|c| c.key() == (subject, number))
    }

    pub fn refs_in(&self, chapter: usize) -> impl Iterator<Item = CardRef> + '_ {
        (0..self.chapters[chapter].cards.len()).map(move |card| CardRef { chapter, card })
    }

    pub fn all_refs(&self) -> impl Iterator<Item = CardRef> + '_ {
        (0..self.chapters.len()).flat_map(|c| self.refs_in(c))
    }

    pub fn total_cards(&self) -> usize {
        self.chapters.iter().map(|c| c.cards.len()).sum()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const SAMPLE: &str = r#"
[chapter]
subject = "history"
number = 9
title = "Test Chapter"
source = "test"

[[card]]
id = "hist-09-001"
kind = "flash"
topic = "T"
origin = "novel"
ref = "p.1"
prompt = "Q?"
answer = "A."

[[card]]
id = "hist-09-002"
kind = "mcq"
topic = "T"
origin = "pyq"
ref = "CBSE 2020"
prompt = "Pick"
options = ["w", "x", "y", "z"]
correct = "c"

[[card]]
id = "hist-09-003"
kind = "ar"
topic = "T"
origin = "novel"
ref = "p.2"
assertion = "A"
reason = "R"
correct = "a"

[[card]]
id = "hist-09-004"
kind = "case"
topic = "T"
origin = "novel"
ref = "p.3"
passage = "Passage text."
[[card.sub]]
prompt = "Sub 1?"
answer = "Ans 1"
marks = 2

[[card]]
id = "hist-09-005"
kind = "match"
topic = "T"
origin = "novel"
ref = "p.4"
prompt = "Match"
pairs = [["a", "1"], ["b", "2"], ["c", "3"]]
"#;

    #[test]
    fn parses_every_shape() {
        let (deck, errors) = Deck::from_sources([("sample".to_string(), SAMPLE)]);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(deck.total_cards(), 5);
        let r = deck.lookup("hist-09-002").unwrap();
        assert_eq!(deck.get(r).kind(), Kind::Mcq);
        let r = deck.lookup("hist-09-004").unwrap();
        match &deck.get(r).body {
            Body::Case { sub, .. } => assert_eq!(sub[0].marks, 2),
            _ => panic!("expected case"),
        }
    }

    #[test]
    fn chapter_assessment_marks_every_card_internal() {
        let internal = SAMPLE.replace(
            "source = \"test\"",
            "source = \"test\"\nassessment = \"internal\"",
        );
        let (deck, errors) = Deck::from_sources([("s".to_string(), internal.as_str())]);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(deck.all_refs().all(|r| !deck.get(r).is_board()));
        let (deck, _) = Deck::from_sources([("s".to_string(), SAMPLE)]);
        assert!(deck.all_refs().all(|r| deck.get(r).is_board()));
    }

    #[test]
    fn later_chapter_replaces_earlier() {
        let replacement = SAMPLE.replace("Test Chapter", "Replaced");
        let (deck, errors) = Deck::from_sources([
            ("a".to_string(), SAMPLE),
            ("b".to_string(), replacement.as_str()),
        ]);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(deck.chapters.len(), 1);
        assert_eq!(deck.chapters[0].meta.title, "Replaced");
    }

    #[test]
    fn bad_file_is_reported_not_fatal() {
        let (deck, errors) =
            Deck::from_sources([("ok".to_string(), SAMPLE), ("bad".to_string(), "nope = ")]);
        assert_eq!(deck.chapters.len(), 1);
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn embedded_content_parses_and_validates() {
        let (deck, errors) = Deck::embedded();
        assert!(errors.is_empty(), "parse errors:\n{}", errors.join("\n"));
        let problems = validate(&deck);
        assert!(problems.is_empty(), "validation:\n{}", problems.join("\n"));
    }
}
