use crate::deck::Subject;
use crate::errors::{AppError, Result};

/// A parsed `:command`. The leading `:` is stripped before parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `:study` (everything due), `:study geo` (a subject), `:study geo 3` (a chapter).
    Study(Option<Subject>, Option<u8>),
    /// `:cram hist 2`: every card in the chapter, shuffled, without touching scheduling.
    Cram(Subject, u8),
    Mode(Option<RecallArg>),
    Browse(Option<String>),
    Stats,
    Home,
    Theme(String),
    Reset(Subject, u8),
    /// `:syllabus all` includes internally-assessed cards in study; `:syllabus board` hides them.
    Syllabus(Option<bool>),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecallArg {
    Type,
    Flip,
}

fn chapter_args(rest: &[&str], verb: &str) -> Result<(Subject, u8)> {
    let usage = || AppError::InvalidCommand(format!("usage: :{verb} <hist|geo|pol|eco> <chapter>"));
    let [subject, number] = rest else {
        return Err(usage());
    };
    let subject = Subject::parse(subject).ok_or_else(usage)?;
    let number = number.parse().map_err(|_| usage())?;
    Ok((subject, number))
}

pub fn parse(input: &str) -> Result<Command> {
    let input = input.trim().trim_start_matches(':').trim();
    let mut words = input.split_whitespace();
    let verb = words.next().unwrap_or("");
    let rest: Vec<&str> = words.collect();
    match verb {
        "study" | "s" | "due" => match rest.as_slice() {
            [] => Ok(Command::Study(None, None)),
            [subject] => {
                let s = Subject::parse(subject).ok_or_else(|| {
                    AppError::InvalidCommand(format!("unknown subject: {subject}"))
                })?;
                Ok(Command::Study(Some(s), None))
            }
            _ => {
                let (s, n) = chapter_args(&rest, "study")?;
                Ok(Command::Study(Some(s), Some(n)))
            }
        },
        "cram" | "c" => {
            let (s, n) = chapter_args(&rest, "cram")?;
            Ok(Command::Cram(s, n))
        }
        "mode" | "m" => match rest.as_slice() {
            [] => Ok(Command::Mode(None)),
            ["type" | "t"] => Ok(Command::Mode(Some(RecallArg::Type))),
            ["flip" | "f"] => Ok(Command::Mode(Some(RecallArg::Flip))),
            _ => Err(AppError::InvalidCommand("usage: :mode [type|flip]".into())),
        },
        "browse" | "b" | "find" | "search" => {
            Ok(Command::Browse((!rest.is_empty()).then(|| rest.join(" "))))
        }
        "stats" => Ok(Command::Stats),
        "home" | "h" => Ok(Command::Home),
        "theme" => match rest.as_slice() {
            [name] => Ok(Command::Theme(name.to_string())),
            _ => Err(AppError::InvalidCommand("usage: :theme <name>".into())),
        },
        "reset" => {
            let (s, n) = chapter_args(&rest, "reset")?;
            Ok(Command::Reset(s, n))
        }
        "syllabus" | "syl" => match rest.as_slice() {
            [] => Ok(Command::Syllabus(None)),
            ["all" | "internal" | "on"] => Ok(Command::Syllabus(Some(true))),
            ["board" | "off"] => Ok(Command::Syllabus(Some(false))),
            _ => Err(AppError::InvalidCommand(
                "usage: :syllabus [board|all]".into(),
            )),
        },
        "q" | "quit" | "exit" => Ok(Command::Quit),
        "" => Err(AppError::InvalidCommand("empty command".into())),
        other => Err(AppError::InvalidCommand(format!(
            "unknown command: {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn study_variants() {
        assert_eq!(parse("study").unwrap(), Command::Study(None, None));
        assert_eq!(
            parse(":study geo").unwrap(),
            Command::Study(Some(Subject::Geography), None)
        );
        assert_eq!(
            parse("study history 2").unwrap(),
            Command::Study(Some(Subject::History), Some(2))
        );
        assert!(parse("study mars").is_err());
    }

    #[test]
    fn cram_and_reset_need_chapter() {
        assert_eq!(
            parse("cram pol 4").unwrap(),
            Command::Cram(Subject::Polsc, 4)
        );
        assert!(parse("cram pol").is_err());
        assert!(parse("reset geo x").is_err());
        assert_eq!(
            parse("reset geo 1").unwrap(),
            Command::Reset(Subject::Geography, 1)
        );
    }

    #[test]
    fn misc() {
        assert_eq!(
            parse("mode flip").unwrap(),
            Command::Mode(Some(RecallArg::Flip))
        );
        assert_eq!(parse("mode").unwrap(), Command::Mode(None));
        assert_eq!(
            parse("browse kind:mcq salt").unwrap(),
            Command::Browse(Some("kind:mcq salt".into()))
        );
        assert_eq!(parse("q").unwrap(), Command::Quit);
        assert_eq!(
            parse("syllabus all").unwrap(),
            Command::Syllabus(Some(true))
        );
        assert_eq!(
            parse("syllabus board").unwrap(),
            Command::Syllabus(Some(false))
        );
        assert!(parse("").is_err());
        assert!(parse("frobnicate").is_err());
    }
}
