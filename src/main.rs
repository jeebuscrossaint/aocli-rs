mod aoc;
mod date;
mod render;
mod store;

use anyhow::{bail, Context, Result};
use clap::{CommandFactory, Parser, Subcommand};
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use aoc::{Client, Verdict};
use store::DayState;

/// Advent of Code from your terminal: fetch inputs, read puzzles, submit answers.
#[derive(Parser)]
#[command(name = "aocli", version, about, after_help = EXAMPLES)]
struct Cli {
    /// Event year (default: the current or most recent event)
    #[arg(short, long, global = true)]
    year: Option<i32>,

    /// Puzzle day (default: today, during the event)
    #[arg(short, long, global = true)]
    day: Option<u32>,

    /// Session cookie to use instead of the saved one
    #[arg(long, global = true, env = "AOC_SESSION", hide_env_values = true)]
    session: Option<String>,

    /// Turn off colors (also respects NO_COLOR)
    #[arg(long, global = true)]
    no_color: bool,

    #[command(subcommand)]
    command: Command,
}

const EXAMPLES: &str = "\
Examples:
  aocli login                 Save your session cookie
  aocli fetch > input.txt     Today's input
  aocli view 5 -y 2023        Read 2023 day 5
  aocli submit 1234           Submit for the next unsolved part
  aocli submit 2 1234         Submit for part 2
  cargo run | aocli submit    Submit the last line your solution prints
  aocli stars -y 2024         Your 2024 calendar";

#[derive(Subcommand)]
enum Command {
    /// Print a puzzle input (cached after the first download)
    #[command(visible_alias = "f")]
    Fetch {
        /// Puzzle day
        day: Option<u32>,
        /// Write to this file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Download again even if cached
        #[arg(short, long)]
        force: bool,
    },
    /// Read a puzzle in the terminal
    #[command(visible_alias = "v", alias = "read")]
    View {
        /// Puzzle day
        day: Option<u32>,
        /// Download again even if cached
        #[arg(short, long)]
        force: bool,
        /// Print straight to the terminal, without a pager
        #[arg(long)]
        no_pager: bool,
    },
    /// Submit an answer: `submit ANSWER`, `submit PART ANSWER`, or pipe it in
    #[command(visible_alias = "s")]
    Submit {
        /// [PART] ANSWER. With no answer, reads the last line of stdin
        #[arg(num_args = 0..=2, value_name = "ARGS")]
        args: Vec<String>,
        /// Part to submit (default: the next unsolved one)
        #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=2))]
        part: Option<u8>,
        /// Send even if this answer is already known to be wrong
        #[arg(long)]
        force: bool,
    },
    /// Show your stars for an event
    #[command(alias = "calendar")]
    Stars,
    /// Open a puzzle (or the event page) in your browser
    #[command(visible_alias = "o")]
    Open {
        /// Puzzle day
        day: Option<u32>,
    },
    /// Save your session cookie
    Login {
        /// The cookie value. Prompted for, hidden, if left out
        session: Option<String>,
    },
    /// Delete the saved session cookie
    Logout,
    /// Show who you are logged in as and where files live
    #[command(alias = "whoami")]
    Status,
    /// Print a shell completion script, e.g. `aocli completions fish`
    Completions { shell: clap_complete::Shell },
}

static COLOR: AtomicBool = AtomicBool::new(false);

fn paint(code: &str, s: impl std::fmt::Display) -> String {
    if COLOR.load(Ordering::Relaxed) {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}
fn green(s: impl std::fmt::Display) -> String { paint("1;32", s) }
fn red(s: impl std::fmt::Display) -> String { paint("1;31", s) }
fn yellow(s: impl std::fmt::Display) -> String { paint("1;33", s) }
fn dim(s: impl std::fmt::Display) -> String { paint("2", s) }
fn bold(s: impl std::fmt::Display) -> String { paint("1", s) }

fn main() -> ExitCode {
    let cli = Cli::parse();
    let color = !cli.no_color
        && std::env::var_os("NO_COLOR").is_none()
        && std::io::stdout().is_terminal();
    COLOR.store(color, Ordering::Relaxed);
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{} {e:#}", red("error:"));
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let session = store::find_session(cli.session.as_deref()).map(|(s, _)| s);
    let client = Client::new(session);
    let pick = |day: Option<u32>| date::resolve(cli.year, day.or(cli.day));

    match cli.command {
        Command::Fetch { day, output, force } => {
            let (year, day) = pick(day)?;
            let input = fetch_input(&client, year, day, force)?;
            match output {
                Some(path) => {
                    store::write(&path, &input)?;
                    eprintln!("Saved {year} day {day} input to {} ({} lines)", path.display(), input.lines().count());
                }
                None => std::io::stdout().write_all(input.as_bytes())?,
            }
        }
        Command::View { day, force, no_pager } => {
            let (year, day) = pick(day)?;
            view(&client, year, day, force, no_pager)?;
        }
        Command::Submit { args, part, force } => {
            let (year, day) = pick(None)?;
            let (part, answer) = submit_args(args, part)?;
            return submit(&client, year, day, part, &answer, force);
        }
        Command::Stars => {
            let year = date::resolve_year(cli.year)?;
            stars(&client, year)?;
        }
        Command::Open { day } => {
            let day = day.or(cli.day);
            let url = match day {
                Some(_) => {
                    let (year, day) = pick(day)?;
                    aoc::url(year, Some(day))
                }
                None => match date::resolve(cli.year, None) {
                    Ok((year, day)) => aoc::url(year, Some(day)),
                    Err(_) => aoc::url(date::resolve_year(cli.year)?, None),
                },
            };
            println!("Opening {url}");
            open::that(&url).context("could not open a browser")?;
        }
        Command::Login { session } => login(session)?,
        Command::Logout => {
            let path = store::session_file();
            if path.exists() {
                std::fs::remove_file(&path)?;
                println!("Removed {}", path.display());
            } else {
                println!("No saved session at {}", path.display());
            }
        }
        Command::Status => status(cli.session.as_deref())?,
        Command::Completions { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "aocli", &mut std::io::stdout());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn fetch_input(client: &Client, year: i32, day: u32, force: bool) -> Result<String> {
    let path = store::day_cache(year, day).join("input.txt");
    if !force {
        if let Some(cached) = store::read(&path) {
            return Ok(cached);
        }
    }
    let input = client.input(year, day)?;
    store::write(&path, &input)?;
    Ok(input)
}

/// The puzzle page, from cache when it can no longer change (both parts solved).
fn puzzle_page(client: &Client, year: i32, day: u32, force: bool) -> Result<String> {
    let path = store::day_cache(year, day).join("puzzle.html");
    if !force {
        if let Some(cached) = store::read(&path) {
            if aoc::page_answers(&cached).len() >= 2 || !client.logged_in() {
                return Ok(cached);
            }
        }
    }
    let html = client.puzzle_page(year, day)?;
    if client.logged_in() {
        store::write(&path, &html)?;
        let mut state = DayState::load(year, day);
        state.sync_answers(&aoc::page_answers(&html));
        state.save(year, day)?;
    }
    Ok(html)
}

fn view(client: &Client, year: i32, day: u32, force: bool, no_pager: bool) -> Result<()> {
    let html = puzzle_page(client, year, day, force)?;
    let width = terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .unwrap_or(80)
        .clamp(40, 100);
    let style = render::Style { color: COLOR.load(Ordering::Relaxed), width };
    let mut out = render::render_puzzle(&html, &style);

    let answers = aoc::page_answers(&html);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    for (i, a) in answers.iter().enumerate() {
        out.push_str(&format!("{} {}\n", green(format!("Part {} answer:", i + 1)), a));
    }
    if !client.logged_in() {
        out.push_str(&dim("Not logged in: only part 1 is shown. Run `aocli login` to see your progress.\n"));
    } else if answers.len() == 2 {
        out.push_str(&yellow("Both parts solved. **\n"));
    }
    page(&out, no_pager)
}

/// Show long output through $PAGER (default `less`) when writing to a terminal.
fn page(text: &str, no_pager: bool) -> Result<()> {
    let tall = terminal_size::terminal_size()
        .map(|(_, h)| text.lines().count() >= h.0 as usize)
        .unwrap_or(false);
    if no_pager || !tall || !std::io::stdout().is_terminal() {
        print!("{text}");
        return Ok(());
    }
    let pager = std::env::var("PAGER").unwrap_or_else(|_| "less".into());
    let mut parts = pager.split_whitespace();
    let Some(cmd) = parts.next() else {
        print!("{text}");
        return Ok(());
    };
    let mut command = std::process::Command::new(cmd);
    command.args(parts);
    if cmd.ends_with("less") && std::env::var_os("LESS").is_none() {
        command.arg("-RFX");
    }
    match command.stdin(std::process::Stdio::piped()).spawn() {
        Ok(mut child) => {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            child.wait()?;
        }
        Err(_) => print!("{text}"),
    }
    Ok(())
}

fn submit_args(args: Vec<String>, part_flag: Option<u8>) -> Result<(Option<u8>, String)> {
    let parse_part = |s: &str| -> Result<u8> {
        match s {
            "1" => Ok(1),
            "2" => Ok(2),
            _ => bail!("part must be 1 or 2, got {s:?}"),
        }
    };
    let (part, answer) = match args.as_slice() {
        [part, answer] => (Some(parse_part(part)?), answer.clone()),
        [answer] => (part_flag, answer.clone()),
        [] => {
            if std::io::stdin().is_terminal() {
                bail!("give an answer: `aocli submit 1234`, or pipe your solution into `aocli submit`");
            }
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            let last = buf.lines().map(str::trim).filter(|l| !l.is_empty()).last();
            match last {
                Some(l) => (part_flag, l.to_string()),
                None => bail!("nothing came in on stdin to submit"),
            }
        }
        _ => unreachable!("clap limits this to 2 values"),
    };
    if part_flag.is_some() && part.is_some() && part_flag != part {
        bail!("part given twice with different values");
    }
    let answer = answer.trim().to_string();
    if answer.is_empty() {
        bail!("the answer is empty");
    }
    Ok((part, answer))
}

fn submit(client: &Client, year: i32, day: u32, part: Option<u8>, answer: &str, force: bool) -> Result<ExitCode> {
    if !client.logged_in() {
        bail!("not logged in. Run `aocli login` first");
    }
    let mut state = DayState::load(year, day);

    // Pick the next unsolved part, checking the site if we don't know yet.
    let part = match part {
        Some(p) => p,
        None => {
            if state.parts[0].correct.is_none() || state.parts[1].correct.is_none() {
                puzzle_page(client, year, day, true)?;
                state = DayState::load(year, day);
            }
            match (&state.parts[0].correct, &state.parts[1].correct) {
                (None, _) => 1,
                (Some(_), None) => 2,
                (Some(_), Some(_)) => {
                    println!("{} {year} day {day} is already fully solved.", yellow("**"));
                    print_known(&state);
                    return Ok(ExitCode::SUCCESS);
                }
            }
        }
    };
    if part == 2 && state.parts[0].correct.is_none() {
        puzzle_page(client, year, day, true)?;
        state = DayState::load(year, day);
        if state.parts[0].correct.is_none() {
            println!("{} part 2 unlocks after you solve part 1. Not sending.", red("✗"));
            return Ok(ExitCode::FAILURE);
        }
    }
    let idx = usize::from(part - 1);
    let known = &state.parts[idx];

    if let Some(correct) = &known.correct {
        if correct == answer {
            println!("{} {answer} is the answer you already got right for part {part}.", green("✓"));
            return Ok(ExitCode::SUCCESS);
        }
        println!(
            "{} part {part} is already solved with {}, which is not {answer}. Not sending.",
            red("✗"),
            bold(correct)
        );
        return Ok(ExitCode::FAILURE);
    }
    if !force {
        if let Some(reason) = known.known_wrong(answer) {
            println!("{} not sending: {reason}. Use --force to send anyway.", red("✗"));
            return Ok(ExitCode::FAILURE);
        }
    }

    println!("{}", dim(format!("Submitting {answer} for {year} day {day} part {part}...")));
    let verdict = client.submit(year, day, part, answer)?;
    let ok = match verdict {
        Verdict::Correct(msg) => {
            state.parts[idx].correct = Some(answer.to_string());
            state.save(year, day)?;
            // The cached page doesn't have part 2 or the new answer yet.
            let _ = std::fs::remove_file(store::day_cache(year, day).join("puzzle.html"));
            println!("{} {}", green("✓ Correct!"), first_sentences(&msg));
            if part == 1 {
                println!("{}", dim("Part 2 is unlocked: `aocli view` to read it."));
            }
            true
        }
        Verdict::Wrong { too_high, too_low, message } => {
            state.parts[idx].record_wrong(answer, too_high, too_low);
            state.save(year, day)?;
            let hint = if too_high {
                " (too high)"
            } else if too_low {
                " (too low)"
            } else {
                ""
            };
            println!("{}{}", red("✗ Wrong"), red(hint));
            println!("{}", dim(message));
            false
        }
        Verdict::TooSoon(msg) => {
            println!("{} {}", yellow("⏳ Too soon."), msg);
            false
        }
        Verdict::WrongLevel(msg) => {
            println!("{} {msg}", yellow("?"));
            puzzle_page(client, year, day, true)?;
            print_known(&DayState::load(year, day));
            false
        }
        Verdict::Unknown(msg) => {
            println!("{} unexpected reply from the site:\n{msg}", yellow("?"));
            false
        }
    };
    Ok(if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn print_known(state: &DayState) {
    for (i, p) in state.parts.iter().enumerate() {
        if let Some(c) = &p.correct {
            println!("  Part {} answer: {}", i + 1, bold(c));
        }
    }
}

/// The success message is long; keep the part that says what happened.
fn first_sentences(msg: &str) -> String {
    let end = msg.find("You have completed").or_else(|| msg.find("You can")).unwrap_or(msg.len());
    msg[..end].trim().to_string()
}

fn stars(client: &Client, year: i32) -> Result<()> {
    if !client.logged_in() {
        bail!("not logged in. Run `aocli login` first");
    }
    let html = client.year_page(year)?;
    let max = date::max_day(year);
    let stars = aoc::calendar_stars(&html, max);
    let total: u32 = stars.iter().map(|&s| s as u32).sum();
    if let Some((name, _)) = aoc::page_user(&html) {
        println!("{} {}", bold(format!("Advent of Code {year}")), dim(format!("· {name}")));
    }
    for (i, &s) in stars.iter().enumerate() {
        let day = i as u32 + 1;
        let unlocked = date::resolve(Some(year), Some(day)).is_ok();
        let marks = match s {
            2 => yellow("**"),
            1 => paint("1;37", "* "),
            _ if unlocked => dim("· "),
            _ => dim("  "),
        };
        let label = if unlocked { format!("{day:>2}") } else { dim(format!("{day:>2}")) };
        print!("  {label} {marks}");
        if day % 5 == 0 || day == max {
            println!();
        }
    }
    println!("{} {total}/{}", yellow("*"), max * 2);
    Ok(())
}

fn login(session: Option<String>) -> Result<()> {
    let raw = match session {
        Some(s) => s,
        None => {
            println!("Get your session cookie: log in at https://adventofcode.com, open devtools,");
            println!("then Application (Storage in Firefox) > Cookies > adventofcode.com > `session`.");
            rpassword::prompt_password("Paste it here (hidden): ")?
        }
    };
    let session = store::clean_session(&raw);
    if session.is_empty() {
        bail!("no cookie given");
    }
    let client = Client::new(Some(session.clone()));
    let html = client.year_page(date::FIRST_YEAR)?;
    let Some((name, _)) = aoc::page_user(&html) else {
        bail!("adventofcode.com didn't accept that cookie. Copy the `session` value again");
    };
    let path = store::save_session(&session)?;
    println!("{} Logged in as {}. Saved to {}", green("✓"), bold(name), path.display());
    Ok(())
}

fn status(flag: Option<&str>) -> Result<()> {
    match store::find_session(flag) {
        None => println!("Session:  {} (run `aocli login`)", red("none")),
        Some((session, source)) => {
            let from = match source {
                store::SessionSource::Flag => "--session / AOC_SESSION".to_string(),
                store::SessionSource::File(p) => p.display().to_string(),
            };
            println!("Session:  from {from}");
            let client = Client::new(Some(session));
            let year = date::latest_year(date::now());
            match client.year_page(year).ok().as_deref().and_then(aoc::page_user) {
                Some((name, stars)) => println!("User:     {} {}", bold(name), yellow(format!("({stars} in {year})"))),
                None => println!("User:     {}", red("cookie rejected or expired, run `aocli login`")),
            }
        }
    }
    println!("Cache:    {}", store::cache_dir().display());
    Ok(())
}
