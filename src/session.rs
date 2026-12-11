//! Building study queues and running one review session: which cards to show, in what order,
//! re-queueing failed learning cards, and the auto-grading rules for objective card kinds.

use std::collections::HashMap;

use crate::clock;
use crate::deck::{CardRef, Deck, Kind};
use crate::srs::{CardState, Rating};

/// What a session draws from.
#[derive(Debug, Clone, PartialEq)]
pub enum Scope {
    All,
    Chapter(usize),
    Cards(Vec<CardRef>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    /// Due + new cards; answers update scheduling.
    Study,
    /// Every card in scope, shuffled; answers are logged but scheduling is untouched.
    Cram,
}

/// Due/new counts for a set of cards, as shown on the home screen.
#[derive(Debug, Default, Clone, Copy)]
pub struct Counts {
    pub total: usize,
    pub due: usize,
    pub new: usize,
    pub mature: usize,
    pub mastery: f64,
}

pub fn counts(
    deck: &Deck,
    refs: impl Iterator<Item = CardRef>,
    states: &HashMap<String, CardState>,
    now: i64,
) -> Counts {
    let day_end = clock::day_end(now);
    let mut c = Counts::default();
    let mut mastery = 0.0;
    for r in refs {
        c.total += 1;
        match states.get(&deck.get(r).id) {
            None => c.new += 1,
            Some(s) => {
                if s.is_due(now, day_end) {
                    c.due += 1;
                }
                if s.is_mature() {
                    c.mature += 1;
                }
                mastery += s.mastery();
            }
        }
    }
    if c.total > 0 {
        c.mastery = mastery / c.total as f64;
    }
    c
}

/// Number of cards first answered today, for the daily new-card cap.
pub fn new_seen_today(states: &HashMap<String, CardState>, now: i64) -> usize {
    let start = clock::day_start(now);
    states
        .values()
        .filter(|s| s.first_seen.is_some_and(|t| t >= start))
        .count()
}

fn scope_refs(deck: &Deck, scope: &Scope) -> Vec<CardRef> {
    match scope {
        Scope::All => deck.all_refs().collect(),
        Scope::Chapter(c) => deck.refs_in(*c).collect(),
        Scope::Cards(refs) => refs.clone(),
    }
}

/// Orders a study queue: due cards (most overdue first), then up to `new_limit` new cards taken
/// round-robin across chapters in deck order, so a mixed session interleaves subjects rather than
/// finishing one chapter before the next. Capped at `size`.
#[allow(clippy::too_many_arguments)]
pub fn build_queue(
    deck: &Deck,
    scope: &Scope,
    kind: SessionKind,
    states: &HashMap<String, CardState>,
    now: i64,
    new_limit: usize,
    size: usize,
    include_internal: bool,
) -> Vec<CardRef> {
    let mut refs = scope_refs(deck, scope);
    // Off-syllabus cards stay out of every session unless asked for. Two exceptions: an explicit
    // card list (re-reviewing a summary's misses), and cramming a chapter that is wholly internal,
    // which is the escape hatch the "not in the board syllabus" toast points to.
    if !include_internal && !matches!(scope, Scope::Cards(_)) {
        let board: Vec<CardRef> = refs
            .iter()
            .copied()
            .filter(|r| deck.get(*r).is_board())
            .collect();
        let whole_internal_chapter = board.is_empty() && matches!(scope, Scope::Chapter(_));
        if !(kind == SessionKind::Cram && whole_internal_chapter) {
            refs = board;
        }
    }
    if kind == SessionKind::Cram {
        let mut refs = refs;
        fastrand::shuffle(&mut refs);
        refs.truncate(size);
        return refs;
    }

    let day_end = clock::day_end(now);
    let mut due: Vec<(i64, CardRef)> = Vec::new();
    let mut new_by_chapter: Vec<Vec<CardRef>> = vec![Vec::new(); deck.chapters.len()];
    for r in refs {
        if !include_internal && !deck.get(r).is_board() {
            continue;
        }
        match states.get(&deck.get(r).id) {
            Some(s) if s.is_due(now, day_end) => due.push((s.due, r)),
            Some(_) => {}
            None => new_by_chapter[r.chapter].push(r),
        }
    }
    due.sort_by_key(|(d, _)| *d);
    let mut queue: Vec<CardRef> = due.into_iter().map(|(_, r)| r).collect();

    // Shuffle within each chapter so repeated sessions don't always open on card 001, but keep
    // the round-robin across chapters deterministic in shape.
    for list in &mut new_by_chapter {
        fastrand::shuffle(list);
    }
    let mut taken = 0;
    let mut round = 0;
    while taken < new_limit {
        let mut any = false;
        for list in &new_by_chapter {
            if let Some(r) = list.get(round) {
                if taken >= new_limit {
                    break;
                }
                queue.push(*r);
                taken += 1;
                any = true;
            }
        }
        if !any {
            break;
        }
        round += 1;
    }
    queue.truncate(size);
    queue
}

/// Where a card failed in-session goes back into the queue: a few cards later, so it comes up
/// again while still fresh but not immediately.
pub const REQUEUE_GAP: usize = 4;

#[derive(Debug, Clone)]
pub struct Answered {
    pub card: CardRef,
    pub rating: Rating,
    pub ms: i64,
}

/// One running session.
#[derive(Debug, Clone)]
pub struct Session {
    pub kind: SessionKind,
    pub scope: Scope,
    pub queue: Vec<CardRef>,
    pub pos: usize,
    pub answered: Vec<Answered>,
    pub started_at: i64,
    /// Distinct cards at the start, for the progress bar.
    pub initial_len: usize,
}

impl Session {
    pub fn new(kind: SessionKind, scope: Scope, queue: Vec<CardRef>, now: i64) -> Self {
        let initial_len = queue.len();
        Self {
            kind,
            scope,
            queue,
            pos: 0,
            answered: Vec::new(),
            started_at: now,
            initial_len,
        }
    }

    pub fn current(&self) -> Option<CardRef> {
        self.queue.get(self.pos).copied()
    }

    pub fn is_done(&self) -> bool {
        self.pos >= self.queue.len()
    }

    /// Records an answer and advances. Again re-queues the card a few places later so it is
    /// seen again this session (in both study and cram modes).
    pub fn answer(&mut self, rating: Rating, ms: i64) {
        let Some(card) = self.current() else { return };
        self.answered.push(Answered { card, rating, ms });
        self.pos += 1;
        if rating == Rating::Again {
            let at = (self.pos + REQUEUE_GAP).min(self.queue.len());
            self.queue.insert(at, card);
        }
    }

    pub fn progress(&self) -> f64 {
        if self.queue.is_empty() {
            1.0
        } else {
            self.pos as f64 / self.queue.len() as f64
        }
    }

    /// Cards whose *first* answer this session was Again or Hard, for "review missed".
    pub fn missed(&self) -> Vec<CardRef> {
        let mut seen = Vec::new();
        let mut missed = Vec::new();
        for a in &self.answered {
            if seen.contains(&a.card) {
                continue;
            }
            seen.push(a.card);
            if a.rating <= Rating::Hard {
                missed.push(a.card);
            }
        }
        missed
    }

    /// Share of first attempts graded Good or Easy.
    pub fn accuracy(&self) -> f64 {
        let mut seen = Vec::new();
        let (mut ok, mut n) = (0, 0);
        for a in &self.answered {
            if seen.contains(&a.card) {
                continue;
            }
            seen.push(a.card);
            n += 1;
            if a.rating >= Rating::Good {
                ok += 1;
            }
        }
        if n == 0 { 0.0 } else { ok as f64 / n as f64 }
    }
}

/// Objective grading for `chrono`: the learner's order (indices into the correct list).
pub fn grade_order(order: &[usize]) -> bool {
    order.iter().enumerate().all(|(i, &v)| i == v)
}

/// Objective grading for `match`: `assign[i]` is the right-hand pair index chosen for left `i`.
pub fn grade_match(assign: &[Option<usize>]) -> bool {
    assign.iter().enumerate().all(|(i, a)| *a == Some(i))
}

/// Default rating for an auto-graded kind.
pub fn auto_rating(kind: Kind, correct: bool) -> Rating {
    debug_assert!(kind.auto_graded());
    if correct { Rating::Good } else { Rating::Again }
}

/// Words that never count toward key-point coverage.
const STOPWORDS: &[&str] = &[
    "the", "and", "for", "that", "this", "with", "from", "were", "was", "are", "which", "their",
    "they", "them", "into", "also", "such", "have", "has", "had", "been", "being", "its", "his",
    "her", "not", "but", "more", "most", "than", "then", "there", "these", "those", "who", "whom",
    "what", "when", "where", "while", "would", "could", "should", "about", "over", "under",
    "between", "through", "other", "some", "many", "much", "very", "only", "each", "people",
    "made", "make", "like",
];

fn keywords(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| {
            (w.len() >= 4 || w.chars().all(|c| c.is_ascii_digit()))
                && !STOPWORDS.contains(&w.as_str())
        })
        .map(|w| w.chars().take(6).collect())
        .collect()
}

/// Rough check of whether a typed answer mentions a key point: at least half of the point's
/// significant words (compared by 6-letter prefix, so "industrialisation" matches
/// "industrial") appear in the answer. Only a hint to keep self-grading honest.
pub fn covers_point(answer: &str, point: &str) -> bool {
    let want = keywords(point);
    if want.is_empty() {
        return false;
    }
    let have = keywords(answer);
    let hits = want.iter().filter(|w| have.contains(w)).count();
    hits * 2 >= want.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::SAMPLE;
    use crate::srs::{Phase, schedule};

    fn deck() -> Deck {
        Deck::from_sources([("s".to_string(), SAMPLE)]).0
    }

    #[test]
    fn queue_puts_due_first_and_caps_new() {
        let deck = deck();
        let now = 10_000_000;
        let mut states = HashMap::new();
        let due = CardState {
            phase: Phase::Review,
            due: now - 10,
            interval_days: 3.0,
            ..CardState::default()
        };
        states.insert("hist-09-003".to_string(), due);
        let q = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Study,
            &states,
            now,
            2,
            50,
            false,
        );
        assert_eq!(q.len(), 3);
        assert_eq!(deck.get(q[0]).id, "hist-09-003");
        assert!(
            q[1..]
                .iter()
                .all(|r| !states.contains_key(&deck.get(*r).id))
        );
    }

    #[test]
    fn queue_skips_not_yet_due() {
        let deck = deck();
        let now = 10_000_000;
        let mut states = HashMap::new();
        let later = schedule(&CardState::default(), Rating::Easy, now);
        for r in deck.all_refs() {
            states.insert(deck.get(r).id.clone(), later);
        }
        let q = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Study,
            &states,
            now,
            10,
            50,
            false,
        );
        assert!(q.is_empty());
        let cram = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Cram,
            &states,
            now,
            10,
            50,
            false,
        );
        assert_eq!(cram.len(), deck.total_cards());
    }

    #[test]
    fn study_queue_skips_internal_cards_unless_asked() {
        let internal = SAMPLE.replace(
            "source = \"test\"",
            "source = \"test\"\nassessment = \"internal\"",
        );
        let deck = Deck::from_sources([("s".to_string(), internal.as_str())]).0;
        let states = HashMap::new();
        let q = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Study,
            &states,
            0,
            10,
            50,
            false,
        );
        assert!(q.is_empty());
        let q = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Study,
            &states,
            0,
            10,
            50,
            true,
        );
        assert_eq!(q.len(), 5);
        let cram = build_queue(
            &deck,
            &Scope::All,
            SessionKind::Cram,
            &states,
            0,
            10,
            50,
            false,
        );
        assert!(
            cram.is_empty(),
            "cramming everything stays on the board syllabus"
        );
        let cram = build_queue(
            &deck,
            &Scope::Chapter(0),
            SessionKind::Cram,
            &states,
            0,
            10,
            50,
            false,
        );
        assert_eq!(
            cram.len(),
            5,
            "a wholly internal chapter can still be crammed"
        );
    }

    #[test]
    fn cram_of_mixed_chapter_skips_internal_cards() {
        let mixed = SAMPLE.replacen(
            "id = \"hist-09-001\"",
            "id = \"hist-09-001\"\nassessment = \"internal\"",
            1,
        );
        let deck = Deck::from_sources([("s".to_string(), mixed.as_str())]).0;
        let states = HashMap::new();
        let cram = |include_internal| {
            build_queue(
                &deck,
                &Scope::Chapter(0),
                SessionKind::Cram,
                &states,
                0,
                10,
                50,
                include_internal,
            )
        };
        let board = cram(false);
        assert_eq!(board.len(), 4);
        assert!(board.iter().all(|r| deck.get(*r).is_board()));
        assert_eq!(cram(true).len(), 5);
    }

    #[test]
    fn again_requeues_and_counts_once_for_accuracy() {
        let deck = deck();
        let refs: Vec<_> = deck.all_refs().collect();
        let mut s = Session::new(SessionKind::Study, Scope::All, refs.clone(), 0);
        s.answer(Rating::Again, 10);
        assert_eq!(s.queue.len(), refs.len() + 1);
        assert_eq!(s.queue[1 + REQUEUE_GAP], refs[0]);
        while !s.is_done() {
            s.answer(Rating::Good, 10);
        }
        assert_eq!(s.missed(), vec![refs[0]]);
        assert!((s.accuracy() - 0.8).abs() < 1e-9);
    }

    #[test]
    fn objective_grading() {
        assert!(grade_order(&[0, 1, 2]));
        assert!(!grade_order(&[1, 0, 2]));
        assert!(grade_match(&[Some(0), Some(1)]));
        assert!(!grade_match(&[Some(1), Some(0)]));
        assert!(!grade_match(&[Some(0), None]));
        assert_eq!(auto_rating(Kind::Mcq, true), Rating::Good);
        assert_eq!(auto_rating(Kind::Ar, false), Rating::Again);
    }

    #[test]
    fn point_coverage_is_lenient_on_word_forms() {
        assert!(covers_point(
            "Gandhi called it off after violence at Chauri Chaura",
            "Violence at Chauri Chaura (1922)"
        ));
        assert!(!covers_point(
            "It was about salt",
            "Violence at Chauri Chaura"
        ));
        assert!(covers_point(
            "rapid industrialisation of Britain",
            "Industrial growth in Britain"
        ));
    }

    #[test]
    fn counts_track_due_and_new() {
        let deck = deck();
        let now = 10_000_000;
        let mut states = HashMap::new();
        states.insert(
            "hist-09-001".to_string(),
            CardState {
                phase: Phase::Review,
                due: now - 1,
                interval_days: 30.0,
                ..CardState::default()
            },
        );
        let c = counts(&deck, deck.all_refs(), &states, now);
        assert_eq!((c.total, c.due, c.new, c.mature), (5, 1, 4, 1));
        assert!(c.mastery > 0.0);
    }
}
