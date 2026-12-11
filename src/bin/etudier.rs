use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Parser;
use etudier::app::App;
use etudier::db::Database;
use etudier::deck::{self, Deck, Kind};
use etudier::errors::{AppError, Result};

/// Revise Class 10 Social Science with flashcards, active recall and spaced repetition.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Validate the question bank (embedded + user decks), print a summary and exit.
    #[arg(long)]
    check: bool,

    /// Write a starter theme to <config_dir>/themes/<NAME>.toml and exit.
    #[arg(long, value_name = "NAME")]
    init_theme: Option<String>,

    /// Use this database file instead of the default in the data directory.
    #[arg(long, value_name = "PATH")]
    db: Option<PathBuf>,
}

fn main() -> Result<()> {
    etudier::clock::init_local_offset();
    let cli = Cli::parse();
    let config_dir = project_dirs()?.config_dir().to_path_buf();

    if let Some(name) = cli.init_theme.as_deref() {
        let path = etudier::theme::scaffold(&config_dir, name)?;
        println!("Wrote {}", path.display());
        return Ok(());
    }

    let (deck, errors) = Deck::load(Some(&config_dir));

    if cli.check {
        return check(&deck, &errors);
    }
    if !errors.is_empty() {
        for e in &errors {
            eprintln!("warning: {e}");
        }
    }

    let db_path = match cli.db {
        Some(p) => p,
        None => project_dirs()?.data_dir().join("etudier.db"),
    };
    let db = Database::open(&db_path)?;

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        ratatui::restore();
        default_hook(info);
    }));

    let mut app = App::new(db, deck, config_dir)?;
    let mut terminal = ratatui::init();
    let result = app.run(&mut terminal);
    ratatui::restore();
    result
}

fn project_dirs() -> Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "etudier").ok_or(AppError::NoDataDir)
}

fn check(deck: &Deck, parse_errors: &[String]) -> Result<()> {
    let problems = deck::validate(deck);
    for ch in &deck.chapters {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        let mut origins: BTreeMap<&str, usize> = BTreeMap::new();
        for c in &ch.cards {
            *kinds.entry(c.kind().label()).or_default() += 1;
            *origins.entry(c.origin.label()).or_default() += 1;
        }
        let kinds: Vec<String> = Kind::ALL
            .iter()
            .filter_map(|k| kinds.get(k.label()).map(|n| format!("{} {n}", k.label())))
            .collect();
        let origins: Vec<String> = origins.iter().map(|(k, n)| format!("{k} {n}")).collect();
        println!(
            "{:<5} {:>2}  {:<42} {:>3} cards   {}   |   {}",
            ch.meta.subject.short(),
            ch.meta.number,
            ch.meta.title,
            ch.cards.len(),
            kinds.join(", "),
            origins.join(", ")
        );
    }
    println!(
        "\n{} chapters, {} cards",
        deck.chapters.len(),
        deck.total_cards()
    );
    for e in parse_errors {
        println!("parse error: {e}");
    }
    for p in &problems {
        println!("problem: {p}");
    }
    if parse_errors.is_empty() && problems.is_empty() {
        println!("ok");
        Ok(())
    } else {
        Err(AppError::Deck(format!(
            "{} parse errors, {} problems",
            parse_errors.len(),
            problems.len()
        )))
    }
}
