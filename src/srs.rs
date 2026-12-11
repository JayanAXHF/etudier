//! Anki-style SM-2 scheduling. Pure functions over `CardState` and a `now` timestamp (unix
//! seconds), so every interval rule is unit-testable without a clock or a database.

pub const LEARNING_STEPS: [i64; 2] = [60, 600];
pub const RELEARNING_STEP: i64 = 600;
pub const START_EASE: f64 = 2.5;
pub const MIN_EASE: f64 = 1.3;
pub const DAY: i64 = 86_400;
/// A card whose interval reaches this many days counts as "mature".
pub const MATURE_DAYS: f64 = 21.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub fn from_i64(n: i64) -> Option<Self> {
        match n {
            1 => Some(Self::Again),
            2 => Some(Self::Hard),
            3 => Some(Self::Good),
            4 => Some(Self::Easy),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Again => "Again",
            Self::Hard => "Hard",
            Self::Good => "Good",
            Self::Easy => "Easy",
        }
    }

    /// Rounded mean, used to fold a case card's sub-question grades into one rating.
    pub fn average(ratings: &[Rating]) -> Rating {
        if ratings.is_empty() {
            return Rating::Good;
        }
        let sum: i64 = ratings.iter().map(|r| *r as i64).sum();
        let mean = (sum as f64 / ratings.len() as f64).round() as i64;
        Rating::from_i64(mean.clamp(1, 4)).unwrap_or(Rating::Good)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    New = 0,
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

impl Phase {
    pub fn from_i64(n: i64) -> Self {
        match n {
            1 => Self::Learning,
            2 => Self::Review,
            3 => Self::Relearning,
            _ => Self::New,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardState {
    pub phase: Phase,
    /// Index into `LEARNING_STEPS` while learning.
    pub step: u8,
    pub due: i64,
    pub interval_days: f64,
    pub ease: f64,
    pub reps: u32,
    pub lapses: u32,
    /// When the card was first answered (for the per-day new-card limit).
    pub first_seen: Option<i64>,
}

impl Default for CardState {
    fn default() -> Self {
        Self {
            phase: Phase::New,
            step: 0,
            due: 0,
            interval_days: 0.0,
            ease: START_EASE,
            reps: 0,
            lapses: 0,
            first_seen: None,
        }
    }
}

impl CardState {
    pub fn is_new(&self) -> bool {
        self.phase == Phase::New
    }

    pub fn is_mature(&self) -> bool {
        self.phase == Phase::Review && self.interval_days >= MATURE_DAYS
    }

    /// Due for study today. Review cards count if due any time before the end of the local day
    /// (`day_end`); learning cards only once their short step has actually elapsed.
    pub fn is_due(&self, now: i64, day_end: i64) -> bool {
        match self.phase {
            Phase::New => false,
            Phase::Review => self.due < day_end,
            Phase::Learning | Phase::Relearning => self.due <= now,
        }
    }

    /// 0.0..=1.0 progress toward maturity, for the mastery bars.
    pub fn mastery(&self) -> f64 {
        match self.phase {
            Phase::New => 0.0,
            Phase::Learning | Phase::Relearning => 0.1,
            Phase::Review => (0.3 + 0.7 * (self.interval_days / MATURE_DAYS)).min(1.0),
        }
    }
}

fn days(d: f64) -> i64 {
    (d * DAY as f64).round() as i64
}

/// Applies one answer to a card and returns its next state.
pub fn schedule(state: &CardState, rating: Rating, now: i64) -> CardState {
    let mut s = *state;
    s.reps += 1;
    s.first_seen.get_or_insert(now);

    match state.phase {
        Phase::New | Phase::Learning => {
            let step = if state.phase == Phase::New {
                0
            } else {
                state.step as usize
            };
            match rating {
                Rating::Again => {
                    s.phase = Phase::Learning;
                    s.step = 0;
                    s.due = now + LEARNING_STEPS[0];
                }
                Rating::Hard => {
                    s.phase = Phase::Learning;
                    s.step = step as u8;
                    // Halfway between this step and the next, like Anki's hard-in-learning.
                    let next = LEARNING_STEPS
                        .get(step + 1)
                        .copied()
                        .unwrap_or(LEARNING_STEPS[step]);
                    s.due = now + (LEARNING_STEPS[step] + next) / 2;
                }
                Rating::Good => {
                    if step + 1 < LEARNING_STEPS.len() {
                        s.phase = Phase::Learning;
                        s.step = (step + 1) as u8;
                        s.due = now + LEARNING_STEPS[step + 1];
                    } else {
                        graduate(&mut s, 1.0, now);
                    }
                }
                Rating::Easy => graduate(&mut s, 4.0, now),
            }
        }
        Phase::Review => {
            let ivl = state.interval_days.max(1.0);
            match rating {
                Rating::Again => {
                    s.lapses += 1;
                    s.ease = (s.ease - 0.2).max(MIN_EASE);
                    s.interval_days = (ivl * 0.5).max(1.0);
                    s.phase = Phase::Relearning;
                    s.step = 0;
                    s.due = now + RELEARNING_STEP;
                }
                Rating::Hard => {
                    s.ease = (s.ease - 0.15).max(MIN_EASE);
                    s.interval_days = (ivl * 1.2).max(ivl + 1.0);
                    s.due = now + days(s.interval_days);
                }
                Rating::Good => {
                    s.interval_days = (ivl * s.ease).max(ivl + 1.0);
                    s.due = now + days(s.interval_days);
                }
                Rating::Easy => {
                    s.ease += 0.15;
                    s.interval_days = (ivl * s.ease * 1.3).max(ivl + 2.0);
                    s.due = now + days(s.interval_days);
                }
            }
        }
        Phase::Relearning => match rating {
            Rating::Again | Rating::Hard => {
                s.due = now + RELEARNING_STEP;
            }
            Rating::Good | Rating::Easy => {
                s.phase = Phase::Review;
                if rating == Rating::Easy {
                    s.interval_days += 1.0;
                }
                s.due = now + days(s.interval_days.max(1.0));
            }
        },
    }
    s
}

fn graduate(s: &mut CardState, interval: f64, now: i64) {
    s.phase = Phase::Review;
    s.step = 0;
    s.interval_days = interval;
    s.due = now + days(interval);
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000_000;

    #[test]
    fn new_card_walks_learning_steps_then_graduates() {
        let s = schedule(&CardState::default(), Rating::Good, NOW);
        assert_eq!(s.phase, Phase::Learning);
        assert_eq!(s.step, 1);
        assert_eq!(s.due, NOW + 600);
        let s = schedule(&s, Rating::Good, NOW);
        assert_eq!(s.phase, Phase::Review);
        assert_eq!(s.interval_days, 1.0);
        assert_eq!(s.due, NOW + DAY);
        assert_eq!(s.first_seen, Some(NOW));
    }

    #[test]
    fn easy_on_new_graduates_immediately() {
        let s = schedule(&CardState::default(), Rating::Easy, NOW);
        assert_eq!(s.phase, Phase::Review);
        assert_eq!(s.interval_days, 4.0);
    }

    #[test]
    fn again_resets_learning() {
        let s = schedule(&CardState::default(), Rating::Good, NOW);
        let s = schedule(&s, Rating::Again, NOW);
        assert_eq!(s.step, 0);
        assert_eq!(s.due, NOW + 60);
    }

    #[test]
    fn review_intervals_grow_by_ease() {
        let s = CardState {
            phase: Phase::Review,
            interval_days: 10.0,
            ..CardState::default()
        };
        let good = schedule(&s, Rating::Good, NOW);
        assert_eq!(good.interval_days, 25.0);
        let hard = schedule(&s, Rating::Hard, NOW);
        assert_eq!(hard.interval_days, 12.0);
        assert!(hard.ease < s.ease);
        let easy = schedule(&s, Rating::Easy, NOW);
        assert!(easy.interval_days > good.interval_days);
    }

    #[test]
    fn lapse_halves_interval_and_relearns() {
        let s = CardState {
            phase: Phase::Review,
            interval_days: 20.0,
            ..CardState::default()
        };
        let s = schedule(&s, Rating::Again, NOW);
        assert_eq!(s.phase, Phase::Relearning);
        assert_eq!(s.lapses, 1);
        assert_eq!(s.interval_days, 10.0);
        assert!((s.ease - 2.3).abs() < 1e-9);
        let s = schedule(&s, Rating::Good, NOW);
        assert_eq!(s.phase, Phase::Review);
        assert_eq!(s.due, NOW + 10 * DAY);
    }

    #[test]
    fn ease_never_drops_below_floor() {
        let mut s = CardState {
            phase: Phase::Review,
            interval_days: 5.0,
            ease: 1.35,
            ..CardState::default()
        };
        for _ in 0..5 {
            s = schedule(&s, Rating::Again, NOW);
            s = schedule(&s, Rating::Good, NOW);
        }
        assert!(s.ease >= MIN_EASE);
    }

    #[test]
    fn due_rules_by_phase() {
        let review = CardState {
            phase: Phase::Review,
            due: NOW + 3_000,
            ..CardState::default()
        };
        assert!(review.is_due(NOW, NOW + 5_000));
        assert!(!review.is_due(NOW, NOW + 1_000));
        let learning = CardState {
            phase: Phase::Learning,
            due: NOW + 30,
            ..CardState::default()
        };
        assert!(!learning.is_due(NOW, NOW + DAY));
        assert!(!CardState::default().is_due(NOW, NOW + DAY));
    }

    #[test]
    fn average_rounds() {
        use Rating::*;
        assert_eq!(Rating::average(&[Again, Good]), Hard);
        assert_eq!(Rating::average(&[Good, Easy, Easy]), Easy);
        assert_eq!(Rating::average(&[]), Good);
    }
}
