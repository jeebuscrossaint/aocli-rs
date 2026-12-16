# aocli

Advent of Code from your terminal. Fetch inputs, read puzzles, submit answers.

Zero dependencies: a 450 KB binary built from std alone. It uses the `curl` already on
your system (Linux, macOS, Windows 10+) for HTTPS.

```
cargo install --git https://github.com/jeebuscrossaint/aocli-rs
```

## Setup

```
aocli login
```

It asks for your session cookie. To find it, log in at adventofcode.com, open devtools,
then go to Application (Storage in Firefox) > Cookies > `session`. The cookie is checked
against the site and saved to `~/.config/aocli/session` (mode 600).
`AOC_SESSION` or `--session` overrides it, and `~/.adventofcode.session` also works.

## Use

```
aocli fetch > input.txt     # today's input (cached after the first download)
aocli view                  # read today's puzzle, with a pager when it's long
aocli submit 1234           # submit to the next unsolved part
aocli submit p2 1234        # or say which part
aocli submit d1 p2 1234     # and which day (also: 1 2 1234)
cargo run | aocli submit    # submit the last line your solution prints
cargo run | aocli submit d1 p2  # same, for day 1 part 2
aocli stars                 # your calendar
aocli open                  # open the puzzle in your browser
aocli status                # who you're logged in as
```

Pick another puzzle with a day and `-y`: `aocli view 5 -y 2023`, `aocli fetch 12 -y 2025 -o input.txt`.
With no day it uses today during December, on the puzzle clock (US Eastern).
When there is no puzzle today, it guesses the day from the folder you are in
(`day05/`), the newest file there with a day in its name (`day05.rs`, `d5.py`,
`dayone.go`, `dayuno.cc`), or the last puzzle you used, and says which it picked.
Events from 2025 on have 12 days.

## It won't waste your guesses

aocli remembers every answer you send. It refuses to send:

- an answer you already got wrong,
- a number at or above one the site called too high, or at or below one it called too low,
- anything for a part you already solved. It tells you whether your answer matches instead.

`--force` sends anyway.

## Shell completions

```
aocli completions fish > ~/.config/fish/completions/aocli.fish
aocli completions bash > ~/.local/share/bash-completion/completions/aocli
aocli completions zsh  > ~/.zfunc/_aocli
```

## Files

| What | Where |
|---|---|
| Session cookie | `~/.config/aocli/session` |
| Inputs and puzzle pages | `~/.cache/aocli/<year>/<day>/` |
| Answers you've tried | `~/.local/share/aocli/<year>/<day>.json` |

Inputs are downloaded once and puzzle pages are cached once both parts are solved,
so aocli stays well within the site's request guidelines. Its User-Agent names this repo.
