use std::collections::HashSet;

use super::{Body, Deck};

/// Content lint, run by `cargo test` and `etudier --check`. Returns one message per problem.
pub fn validate(deck: &Deck) -> Vec<String> {
    let mut problems = Vec::new();
    for chapter in &deck.chapters {
        let prefix = format!(
            "{}-{:02}-",
            chapter.meta.subject.short(),
            chapter.meta.number
        );
        let mut headlines = HashSet::new();
        for card in &chapter.cards {
            let mut fail = |msg: String| problems.push(format!("{}: {msg}", card.id));
            if !card.id.starts_with(&prefix) {
                fail(format!("id should start with {prefix}"));
            }
            if card.reference.trim().is_empty() {
                fail("empty ref".into());
            }
            if card.topic.trim().is_empty() {
                fail("empty topic".into());
            }
            if card.headline().trim().is_empty() {
                fail("empty prompt".into());
            }
            if !headlines.insert(card.headline().trim().to_lowercase()) {
                fail("duplicate prompt within chapter".into());
            }
            match &card.body {
                Body::Flash { answer, .. } => {
                    if answer.trim().is_empty() {
                        fail("empty answer".into());
                    }
                }
                Body::Short { answer, points, .. } | Body::Long { answer, points, .. } => {
                    if answer.trim().is_empty() {
                        fail("empty answer".into());
                    }
                    if points.is_empty() {
                        fail("written answers need key points".into());
                    }
                }
                Body::Mcq {
                    options, correct, ..
                } => {
                    if options.len() != 4 {
                        fail(format!("mcq needs 4 options, has {}", options.len()));
                    }
                    if !('a'..='d').contains(correct) {
                        fail(format!("mcq correct must be a-d, got {correct}"));
                    }
                    let distinct: HashSet<_> = options.iter().map(|o| o.trim()).collect();
                    if distinct.len() != options.len() {
                        fail("mcq options must be distinct".into());
                    }
                }
                Body::Ar {
                    assertion,
                    reason,
                    correct,
                } => {
                    if assertion.trim().is_empty() || reason.trim().is_empty() {
                        fail("a/r needs assertion and reason".into());
                    }
                    if !('a'..='d').contains(correct) {
                        fail(format!("a/r correct must be a-d, got {correct}"));
                    }
                }
                Body::Case { passage, sub, .. } => {
                    if passage.trim().is_empty() {
                        fail("case needs a passage".into());
                    }
                    if sub.is_empty() {
                        fail("case needs sub-questions".into());
                    }
                    if sub.iter().any(|q| q.answer.trim().is_empty()) {
                        fail("case sub-question without answer".into());
                    }
                }
                Body::Chrono { items, .. } => {
                    if items.len() < 3 {
                        fail("chrono needs at least 3 items".into());
                    }
                }
                Body::Match { pairs, .. } => {
                    if pairs.len() < 3 {
                        fail("match needs at least 3 pairs".into());
                    }
                    let rights: HashSet<_> = pairs.iter().map(|[_, r]| r.trim()).collect();
                    if rights.len() != pairs.len() {
                        fail("match right-hand items must be distinct".into());
                    }
                }
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::super::tests::SAMPLE;
    use super::*;

    #[test]
    fn sample_is_clean() {
        let (deck, _) = Deck::from_sources([("s".to_string(), SAMPLE)]);
        assert!(validate(&deck).is_empty(), "{:?}", validate(&deck));
    }

    #[test]
    fn catches_bad_mcq_and_prefix() {
        let bad = SAMPLE
            .replace("correct = \"c\"", "correct = \"e\"")
            .replace("hist-09-001", "geo-01-001");
        let (deck, _) = Deck::from_sources([("s".to_string(), bad.as_str())]);
        let problems = validate(&deck);
        assert!(problems.iter().any(|p| p.contains("a-d")));
        assert!(problems.iter().any(|p| p.contains("should start with")));
    }
}
