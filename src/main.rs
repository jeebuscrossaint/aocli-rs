//! aocli: Advent of Code from your terminal. No dependencies beyond std and
//! the system `curl`.

/// Build an [`Error`] from a format string.
macro_rules! err {
    ($($t:tt)*) => { $crate::Error(format!($($t)*)) };
}
/// Return early with an [`Error`].
macro_rules! bail {
    ($($t:tt)*) => { return Err(err!($($t)*)) };
}

mod aoc;
mod date;
mod guess;
mod html;
mod parse;
mod render;
mod store;

use std::fmt::Display;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use aoc::Client;
use parse::Verdict;
use store::DayState;

#[derive(Debug)]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;

impl<E: std::error::Error> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.to_string())
    }
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
aocli: Advent of Code from your terminal

Usage: aocli <command> [day] [options]

Commands:
  fetch, f      Print a puzzle input (downloaded once, then cached)
  view, v       Read a puzzle in the terminal
  submit, s     Submit an answer
  stars         Show your stars for an event
  open, o       Open a puzzle in your browser
  login         Save your session cookie
  logout        Delete the saved session cookie
  status        Show who you are logged in as
  completions   Print a shell completion script (bash, zsh, fish)

Options:
  -y, --year <YEAR>    Event year (default: the current or latest event)
  -d, --day <DAY>      Puzzle day (default: today; after the event, guessed
                       from your folder or the last puzzle you used)
      --session <S>    Session cookie to use [env: AOC_SESSION]
      --no-color       Turn off colors (NO_COLOR works too)
  -h, --help           Help, also per command: aocli submit -h
  -V, --version        Version

Examples:
  aocli login                 Save your session cookie
  aocli fetch > input.txt     Today's input
  aocli view 5 -y 2023        Read 2023 day 5
  aocli submit 1234           Submit for the next unsolved part
  aocli submit p2 1234        Submit for part 2
  aocli submit d1 p2 1234     Submit for day 1, part 2
  cargo run | aocli submit    Submit the last line your solution prints
  aocli stars -y 2024         Your 2024 calendar
";

fn command_help(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "fetch" => "\
Usage: aocli fetch [day] [-y year] [-o file] [-f]

Print a puzzle input. It is downloaded once and cached after that.
  -o, --output <FILE>  Write to a file instead of stdout
  -f, --force          Download again even if cached
",
        "view" => "\
Usage: aocli view [day] [-y year] [-f] [--no-pager]

Read a puzzle in the terminal, with your answers if you solved it.
  -f, --force     Download again even if cached
      --no-pager  Print straight to the terminal
",
        "submit" => "\
Usage: aocli submit [day] [part] <answer>
       <command> | aocli submit [day] [part]

  aocli submit 1234            Next unsolved part
  aocli submit p2 1234         Part 2
  aocli submit d1 p2 1234      Day 1, part 2 (or: 1 2 1234, day1 part2 1234)
  ./sol | aocli submit d1      Day 1, answer from the last line printed

Day and part go before the answer, as `d1`/`day1` and `p2`/`part2`, or
as plain numbers when an answer follows. With no part, sends to the next
unsolved part. With no answer, reads stdin and sends the last non-empty line.
Answers already known to be wrong are not sent: repeats, and numbers
past one the site called too high or too low.
  -p, --part <1|2>  Part to submit
  -f, --force       Send even if the answer is known to be wrong
",
        "stars" => "Usage: aocli stars [-y year]\n\nShow your stars for an event.\n",
        "open" => "Usage: aocli open [day] [-y year]\n\nOpen a puzzle, or the event page, in your browser.\n",
        "login" => "Usage: aocli login [cookie]\n\nSave your session cookie. Asks for it (hidden) if not given.\n",
        "logout" => "Usage: aocli logout\n\nDelete the saved session cookie.\n",
        "status" => "Usage: aocli status\n\nShow who you are logged in as and where files live.\n",
        "completions" => "\
Usage: aocli completions <bash|zsh|fish>

  aocli completions fish > ~/.config/fish/completions/aocli.fish
  aocli completions bash > ~/.local/share/bash-completion/completions/aocli
  aocli completions zsh  > ~/.zfunc/_aocli
",
        _ => return None,
    })
}

fn canonical(cmd: &str) -> &str {
    match cmd {
        "f" | "input" => "fetch",
        "v" | "read" => "view",
        "s" => "submit",
        "o" => "open",
        "calendar" => "stars",
        "whoami" => "status",
        c => c,
    }
}

#[derive(Default)]
struct Args {
    command: Option<String>,
    positional: Vec<String>,
    year: Option<i32>,
    day: Option<u32>,
    session: Option<String>,
    output: Option<PathBuf>,
    part: Option<u8>,
    force: bool,
    no_pager: bool,
    no_color: bool,
    help: bool,
    version: bool,
}

fn number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T> {
    value
        .parse()
        .map_err(|_| err!("{flag} needs a number, got {value:?}"))
}

fn parse_args(raw: impl IntoIterator<Item = String>) -> Result<Args> {
    let mut args = Args::default();
    let mut it = raw.into_iter();
    let mut only_positional = false;
    while let Some(arg) = it.next() {
        // Negative numbers are answers, not options.
        let is_option = !only_positional
            && arg.len() > 1
            && arg.starts_with('-')
            && arg.parse::<i128>().is_err();
        if !is_option {
            match args.command {
                None => args.command = Some(canonical(&arg).to_string()),
                Some(_) => args.positional.push(arg),
            }
            continue;
        }
        if arg == "--" {
            only_positional = true;
            continue;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = || -> Result<String> {
            inline
                .clone()
                .or_else(|| it.next())
                .ok_or_else(|| err!("{flag} needs a value"))
        };
        match flag.as_str() {
            "-y" | "--year" => args.year = Some(number(&flag, &value()?)?),
            "-d" | "--day" => args.day = Some(number(&flag, &value()?)?),
            "-p" | "--part" => {
                let p = value()?;
                args.part = Some(match p.as_str() {
                    "1" => 1,
                    "2" => 2,
                    _ => bail!("--part must be 1 or 2, got {p:?}"),
                });
            }
            "-o" | "--output" => args.output = Some(PathBuf::from(value()?)),
            "--session" => args.session = Some(value()?),
            "-f" | "--force" | "--refresh" => args.force = true,
            "--no-pager" => args.no_pager = true,
            "--no-color" => args.no_color = true,
            "-h" | "--help" => args.help = true,
            "-V" | "--version" => args.version = true,
            _ => bail!("unknown option {flag}. See `aocli --help`"),
        }
    }
    if args.session.is_none() {
        args.session = std::env::var("AOC_SESSION").ok();
    }
    Ok(args)
}

// ---------------------------------------------------------------- terminal

static COLOR: AtomicBool = AtomicBool::new(false);

fn paint(code: &str, s: impl Display) -> String {
    if COLOR.load(Ordering::Relaxed) {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}
fn green(s: impl Display) -> String {
    paint("1;32", s)
}
fn red(s: impl Display) -> String {
    paint("1;31", s)
}
fn yellow(s: impl Display) -> String {
    paint("1;33", s)
}
fn dim(s: impl Display) -> String {
    paint("2", s)
}
fn bold(s: impl Display) -> String {
    paint("1", s)
}

/// Terminal (columns, rows), if stdout or stderr is a terminal.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd", target_os = "dragonfly"))]
fn term_size() -> Option<(usize, usize)> {
    use std::ffi::{c_int, c_ulong};
    #[repr(C)]
    struct Winsize {
        rows: u16,
        cols: u16,
        x: u16,
        y: u16,
    }
    extern "C" {
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const TIOCGWINSZ: c_ulong = 0x5413;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const TIOCGWINSZ: c_ulong = 0x4008_7468;
    for fd in [1, 2] {
        let mut ws = Winsize { rows: 0, cols: 0, x: 0, y: 0 };
        // SAFETY: TIOCGWINSZ writes one Winsize into the pointer we pass.
        if unsafe { ioctl(fd, TIOCGWINSZ, &mut ws as *mut Winsize) } == 0 && ws.cols > 0 {
            return Some((ws.cols as usize, ws.rows as usize));
        }
    }
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "freebsd", target_os = "openbsd", target_os = "netbsd", target_os = "dragonfly")))]
fn term_size() -> Option<(usize, usize)> {
    let cols = std::env::var("COLUMNS").ok()?.parse().ok()?;
    let rows = std::env::var("LINES").ok().and_then(|r| r.parse().ok()).unwrap_or(24);
    Some((cols, rows))
}

// ---------------------------------------------------------------- main

/// Exit quietly when the reader goes away (`aocli fetch | head`), like other
/// Unix tools, instead of panicking on a broken pipe.
fn reset_sigpipe() {
    #[cfg(unix)]
    {
        extern "C" {
            fn signal(signum: std::ffi::c_int, handler: usize) -> usize;
        }
        const SIGPIPE: std::ffi::c_int = 13;
        const SIG_DFL: usize = 0;
        // SAFETY: restoring the default action for SIGPIPE is always sound.
        unsafe {
            signal(SIGPIPE, SIG_DFL);
        }
    }
}

fn main() -> ExitCode {
    reset_sigpipe();
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {}", e.0);
            return ExitCode::from(2);
        }
    };
    let color = !args.no_color
        && std::env::var_os("NO_COLOR").is_none()
        && std::io::stdout().is_terminal();
    COLOR.store(color, Ordering::Relaxed);
    match run(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{} {}", red("error:"), e.0);
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<ExitCode> {
    if args.version {
        println!("aocli {VERSION}");
        return Ok(ExitCode::SUCCESS);
    }
    let Some(cmd) = args.command.clone() else {
        print!("{HELP}");
        return Ok(if args.help { ExitCode::SUCCESS } else { ExitCode::from(2) });
    };
    if cmd == "help" {
        match args.positional.first() {
            Some(c) => match command_help(canonical(c)) {
                Some(h) => print!("{h}"),
                None => bail!("no command {c:?}. See `aocli --help`"),
            },
            None => print!("{HELP}"),
        }
        return Ok(ExitCode::SUCCESS);
    }
    if args.help {
        match command_help(&cmd) {
            Some(h) => print!("{h}"),
            None => print!("{HELP}"),
        }
        return Ok(ExitCode::SUCCESS);
    }

    let session = store::find_session(args.session.as_deref()).map(|(s, _)| s);
    let client = Client::new(session);
    // A day given as the first positional, else -d.
    let pos_day = || -> Result<Option<u32>> {
        match args.positional.first() {
            Some(d) => match tag(d) {
                Some((Some(day), None)) => Ok(Some(day)),
                _ => Ok(Some(number("day", d)?)),
            },
            None => Ok(args.day),
        }
    };
    let too_many = |n: usize| -> Result<()> {
        if args.positional.len() > n {
            bail!("too many arguments for `{cmd}`. See `aocli {cmd} -h`");
        }
        Ok(())
    };

    match cmd.as_str() {
        "fetch" => {
            too_many(1)?;
            let (year, day) = pick(&cmd, args.year, pos_day()?)?;
            let input = fetch_input(&client, year, day, args.force)?;
            match &args.output {
                Some(path) => {
                    store::write(path, &input)?;
                    eprintln!(
                        "Saved {year} day {day} input to {} ({} lines)",
                        path.display(),
                        input.lines().count()
                    );
                }
                None => std::io::stdout().write_all(input.as_bytes())?,
            }
        }
        "view" => {
            too_many(1)?;
            let (year, day) = pick(&cmd, args.year, pos_day()?)?;
            view(&client, year, day, args.force, args.no_pager)?;
        }
        "submit" => {
            let (day, part, answer) = submit_args(&args.positional, args.day, args.part)?;
            let (year, day) = pick(&cmd, args.year, day)?;
            return submit(&client, year, day, part, &answer, args.force);
        }
        "stars" => {
            too_many(0)?;
            stars(&client, date::resolve_year(args.year)?)?;
        }
        "open" => {
            too_many(1)?;
            let day = pos_day()?;
            let url = match pick(&cmd, args.year, day) {
                Ok((year, day)) => aoc::url(year, Some(day)),
                Err(e) if day.is_some() => return Err(e),
                Err(_) => aoc::url(date::resolve_year(args.year)?, None),
            };
            println!("Opening {url}");
            open_browser(&url)?;
        }
        "login" => {
            too_many(1)?;
            login(args.positional.first().cloned())?;
        }
        "logout" => {
            let path = store::session_file();
            if path.exists() {
                std::fs::remove_file(&path)?;
                println!("Removed {}", path.display());
            } else {
                println!("No saved session at {}", path.display());
            }
        }
        "status" => status(args.session.as_deref())?,
        "completions" => {
            let shell = args.positional.first().map(String::as_str).unwrap_or("");
            match completions(shell) {
                Some(script) => print!("{script}"),
                None => bail!("pick a shell: `aocli completions bash`, `zsh` or `fish`"),
            }
        }
        other => bail!("unknown command {other:?}. See `aocli --help`"),
    }
    Ok(ExitCode::SUCCESS)
}

/// Which puzzle a command means: the day given, else today's puzzle, else a
/// guess from the folder you are in or the last puzzle you used.
fn pick(cmd: &str, year: Option<i32>, day: Option<u32>) -> Result<(i32, u32)> {
    let picked = match day.or_else(|| date::today(year).map(|(_, d)| d)) {
        Some(d) => date::resolve(year, Some(d))?,
        None => {
            let year = year.unwrap_or_else(|| date::latest_year(date::now()));
            // Fails with the right message for a year with no event yet.
            date::resolve(Some(year), Some(1))?;
            let found = guess::candidates(year)
                .into_iter()
                .find(|&(d, _)| date::resolve(Some(year), Some(d)).is_ok());
            let Some((day, why)) = found else {
                let max = date::max_day(year);
                let how = if cmd == "submit" {
                    "`aocli submit d3 1234`".to_string()
                } else {
                    format!("`aocli {cmd} 3`")
                };
                bail!("no puzzle today ({year} has days 1-{max}), so pass a day: {how}");
            };
            eprintln!("{}", dim(format!("Using {year} day {day} ({why}). Pass -d to pick another.")));
            (year, day)
        }
    };
    store::save_last(picked.0, picked.1);
    Ok(picked)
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
            if parse::page_answers(&cached).len() >= 2 || !client.logged_in() {
                return Ok(cached);
            }
        }
    }
    let html = client.puzzle_page(year, day)?;
    if client.logged_in() {
        store::write(&path, &html)?;
        let mut state = DayState::load(year, day);
        state.sync_answers(&parse::page_answers(&html));
        state.save(year, day)?;
    }
    Ok(html)
}

fn view(client: &Client, year: i32, day: u32, force: bool, no_pager: bool) -> Result<()> {
    let html = puzzle_page(client, year, day, force)?;
    let width = term_size().map(|(w, _)| w).unwrap_or(80).clamp(40, 100);
    let style = render::Style {
        color: COLOR.load(Ordering::Relaxed),
        width,
    };
    let mut out = render::render_puzzle(&html, &style);

    let answers = parse::page_answers(&html);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    for (i, a) in answers.iter().enumerate() {
        out += &format!("{} {a}\n", green(format!("Part {} answer:", i + 1)));
    }
    if !client.logged_in() {
        out += &dim("Not logged in: only part 1 is shown. Run `aocli login` to see your progress.");
        out.push('\n');
    } else if answers.len() == 2 {
        out += &yellow("Both parts solved. **");
        out.push('\n');
    }
    page(&out, no_pager)
}

/// Show long output through $PAGER (default `less`) when writing to a terminal.
fn page(text: &str, no_pager: bool) -> Result<()> {
    let tall = term_size().is_some_and(|(_, rows)| text.lines().count() >= rows);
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

/// What `submit` should send: `(day, part, answer)`. `d1`/`day1` and
/// `p2`/`part2` can go anywhere; plain numbers before the answer read as
/// `[day] [part]`, so `1 2 1234` is day 1, part 2.
fn submit_args(
    positional: &[String],
    day_flag: Option<u32>,
    part_flag: Option<u8>,
) -> Result<(Option<u32>, Option<u8>, String)> {
    let (mut day, mut part) = (day_flag, part_flag.map(u32::from));
    let mut rest = Vec::new();
    for p in positional {
        match tag(p) {
            Some((d, n)) => {
                if let Some(d) = d {
                    merge(&mut day, d, "day")?;
                }
                if let Some(n) = n {
                    merge(&mut part, n, "part")?;
                }
            }
            None => rest.push(p),
        }
    }
    let answer = match rest.as_slice() {
        [d, p, answer] => {
            merge(&mut day, number("day", d)?, "day")?;
            merge(&mut part, number("part", p)?, "part")?;
            answer.to_string()
        }
        [p, answer] => {
            merge(&mut part, number("part", p)?, "part")?;
            answer.to_string()
        }
        [answer] => answer.to_string(),
        [] => {
            if std::io::stdin().is_terminal() {
                bail!("give an answer: `aocli submit 1234`, or pipe your solution into `aocli submit`");
            }
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            match buf.lines().map(str::trim).filter(|l| !l.is_empty()).last() {
                Some(l) => l.to_string(),
                None => bail!("nothing came in on stdin to submit"),
            }
        }
        _ => bail!("too many arguments for `submit`. See `aocli submit -h`"),
    };
    let part = match part {
        None => None,
        Some(n @ (1 | 2)) => Some(n as u8),
        Some(n) => bail!("part must be 1 or 2, got {n}"),
    };
    let answer = answer.trim().to_string();
    if answer.is_empty() {
        bail!("the answer is empty");
    }
    Ok((day, part, answer))
}

/// Set `slot`, unless it already holds a different value.
fn merge(slot: &mut Option<u32>, value: u32, what: &str) -> Result<()> {
    match *slot {
        Some(v) if v != value => bail!("{what} given twice: {v} and {value}"),
        _ => *slot = Some(value),
    }
    Ok(())
}

/// A day and/or part written as a word: `d1`, `day1`, `p2`, `part2`, `d1p2`.
/// Lowercase only, so answers made of capital letters are never mistaken for one.
fn tag(s: &str) -> Option<(Option<u32>, Option<u32>)> {
    let (d, p) = match s.find('p') {
        Some(i) => (&s[..i], Some(&s[i..])),
        None => (s, None),
    };
    let after = |s: &str, prefixes: [&str; 2]| -> Option<u32> {
        let rest = prefixes.iter().find_map(|p| s.strip_prefix(p))?;
        let ok = (1..=2).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_digit());
        ok.then(|| rest.parse().ok()).flatten()
    };
    let day = if d.is_empty() { None } else { Some(after(d, ["day", "d"])?) };
    let part = match p {
        Some(p) => Some(after(p, ["part", "p"])?),
        None => None,
    };
    (day.is_some() || part.is_some()).then_some((day, part))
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
            if state.parts.iter().any(|p| p.correct.is_none()) {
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
    let ok = match client.submit(year, day, part, answer)? {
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
            let hint = match (too_high, too_low) {
                (true, _) => " (too high)",
                (_, true) => " (too low)",
                _ => "",
            };
            println!("{}", red(format!("✗ Wrong{hint}")));
            println!("{}", dim(message));
            false
        }
        Verdict::TooSoon(msg) => {
            println!("{} {msg}", yellow("⏳ Too soon."));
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
fn first_sentences(msg: &str) -> &str {
    let end = msg
        .find("You have completed")
        .or_else(|| msg.find("You can"))
        .unwrap_or(msg.len());
    msg[..end].trim()
}

fn stars(client: &Client, year: i32) -> Result<()> {
    if !client.logged_in() {
        bail!("not logged in. Run `aocli login` first");
    }
    let html = client.year_page(year)?;
    let max = date::max_day(year);
    let stars = parse::calendar_stars(&html, max);
    let total: u32 = stars.iter().map(|&s| u32::from(s)).sum();
    if let Some((name, _)) = parse::page_user(&html) {
        println!("{} {}", bold(format!("Advent of Code {year}")), dim(format!("· {name}")));
    }
    for (i, &s) in stars.iter().enumerate() {
        let day = i as u32 + 1;
        let unlocked = date::resolve(Some(year), Some(day)).is_ok();
        let marks = match s {
            2 => yellow("**"),
            1 => paint("1;37", "* "),
            _ if unlocked => dim("· "),
            _ => "  ".to_string(),
        };
        let label = if unlocked {
            format!("{day:>2}")
        } else {
            dim(format!("{day:>2}"))
        };
        print!("  {label} {marks}");
        if day % 5 == 0 || day == max {
            println!();
        }
    }
    println!("{} {total}/{}", yellow("*"), max * 2);
    Ok(())
}

/// Read a line from the terminal without echoing it.
fn read_hidden(prompt: &str) -> Result<String> {
    eprint!("{prompt}");
    std::io::stderr().flush()?;
    #[cfg(unix)]
    {
        let tty = std::fs::File::open("/dev/tty")?;
        let stty = |arg: &str| {
            std::process::Command::new("stty")
                .arg(arg)
                .stdin(tty.try_clone().expect("tty handle"))
                .status()
        };
        let hidden = stty("-echo").is_ok_and(|s| s.success());
        let mut line = String::new();
        let res = std::io::BufReader::new(&tty).read_line(&mut line);
        if hidden {
            let _ = stty("echo");
            eprintln!();
        }
        res?;
        Ok(line)
    }
    #[cfg(not(unix))]
    {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        Ok(line)
    }
}

fn login(session: Option<String>) -> Result<()> {
    let raw = match session {
        Some(s) => s,
        None => {
            println!("Get your session cookie: log in at https://adventofcode.com, open devtools,");
            println!("then Application (Storage in Firefox) > Cookies > adventofcode.com > `session`.");
            read_hidden("Paste it here (hidden): ")?
        }
    };
    let session = store::clean_session(&raw);
    if session.is_empty() {
        bail!("no cookie given");
    }
    let html = Client::new(Some(session.clone())).year_page(date::FIRST_YEAR)?;
    let Some((name, _)) = parse::page_user(&html) else {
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
            let year = date::latest_year(date::now());
            let page = Client::new(Some(session)).year_page(year).ok();
            match page.as_deref().and_then(parse::page_user) {
                Some((name, stars)) => println!("User:     {} {}", bold(name), yellow(format!("({stars} in {year})"))),
                None => println!("User:     {}", red("cookie rejected or expired, run `aocli login`")),
            }
        }
    }
    println!("Cache:    {}", store::cache_dir().display());
    Ok(())
}

fn open_browser(url: &str) -> Result<()> {
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    std::process::Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| err!("could not open a browser with {cmd}: {e}"))?;
    Ok(())
}

fn completions(shell: &str) -> Option<&'static str> {
    Some(match shell {
        "bash" => include_str!("../completions/aocli.bash"),
        "zsh" => include_str!("../completions/_aocli"),
        "fish" => include_str!("../completions/aocli.fish"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Args {
        parse_args(s.split_whitespace().map(String::from)).unwrap()
    }

    #[test]
    fn parses_flags_anywhere() {
        let a = args("view 5 -y 2023 --no-pager");
        assert_eq!(a.command.as_deref(), Some("view"));
        assert_eq!(a.positional, ["5"]);
        assert_eq!(a.year, Some(2023));
        assert!(a.no_pager);
        let a = args("-y 2022 s --part=2 --year=2021 77");
        assert_eq!(a.command.as_deref(), Some("submit"));
        assert_eq!((a.year, a.part), (Some(2021), Some(2)));
        assert_eq!(a.positional, ["77"]);
    }

    #[test]
    fn negative_answers_are_positional() {
        let a = args("submit 1 -42");
        assert_eq!(a.positional, ["1", "-42"]);
    }

    #[test]
    fn rejects_unknown_and_missing() {
        assert!(parse_args(["view".into(), "--nope".into()]).is_err());
        assert!(parse_args(["view".into(), "-y".into()]).is_err());
        assert!(parse_args(["view".into(), "-y".into(), "abc".into()]).is_err());
    }

    #[test]
    fn submit_arg_shapes() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let ok = |v: &[&str], d, p| submit_args(&s(v), d, p).unwrap();
        assert_eq!(ok(&["99"], None, None), (None, None, "99".into()));
        assert_eq!(ok(&["2", "99"], None, None), (None, Some(2), "99".into()));
        assert_eq!(ok(&["99"], None, Some(1)), (None, Some(1), "99".into()));
        assert_eq!(ok(&["1", "2", "99"], None, None), (Some(1), Some(2), "99".into()));
        assert_eq!(ok(&["d1", "p2", "99"], None, None), (Some(1), Some(2), "99".into()));
        assert_eq!(ok(&["99", "part2", "day12"], None, None), (Some(12), Some(2), "99".into()));
        assert_eq!(ok(&["d1p2", "99"], None, None), (Some(1), Some(2), "99".into()));
        assert_eq!(ok(&["p2", "99"], Some(4), None), (Some(4), Some(2), "99".into()));
        assert_eq!(ok(&["D1"], None, None), (None, None, "D1".into()));
        assert_eq!(ok(&["day"], None, None), (None, None, "day".into()));
        assert!(submit_args(&s(&["3", "99"]), None, None).is_err());
        assert!(submit_args(&s(&["p3", "99"]), None, None).is_err());
        assert!(submit_args(&s(&["1", "99"]), None, Some(2)).is_err());
        assert!(submit_args(&s(&["d1", "99"]), Some(2), None).is_err());
        assert!(submit_args(&s(&["1", "2", "3", "99"]), None, None).is_err());
    }
}
