//! `docs/tutorial.md`, run as it is written. Its blocks of commands are
//! marked with a comment that says how each is tested; the last section of
//! the page says what each comment means. A command's output must hold the
//! lines the page shows under it, in their order, and the command must exit
//! as the comment says.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// How a block is tested, as its comment says.
#[derive(Debug, PartialEq)]
enum Mark {
    /// Played as `new` leaves the entries, without the network.
    New,
    Run { exit: Option<i32>, lines: Option<usize> },
    Skip,
}

/// A command and the lines the page shows under it.
struct Step {
    command: String,
    shown: Vec<String>,
}

struct Block {
    mark: Mark,
    steps: Vec<Step>,
    /// The line of the page the block starts on, for messages.
    at: usize,
}

fn mark(comment: &str) -> Mark {
    let words = comment.trim().strip_prefix("test:").unwrap_or_else(|| panic!("a test comment starts with `test:`: {comment}")).trim();
    if words == "new" {
        return Mark::New;
    }
    if let Some(why) = words.strip_prefix("skip") {
        assert!(why.trim_start_matches(',').trim().len() > 3, "a skipped block says why: {comment}");
        return Mark::Skip;
    }
    let mut parts = words.split_whitespace();
    assert_eq!(parts.next(), Some("run"), "a test comment is `new`, `run …` or `skip, …`: {comment}");
    let (mut exit, mut lines) = (Some(0), None);
    for part in parts {
        match part.split_once('=') {
            Some(("exit", "any")) => exit = None,
            Some(("exit", n)) => exit = Some(n.parse().expect("exit=<number>")),
            Some(("lines", n)) => lines = Some(n.parse().expect("lines=<number>")),
            _ => panic!("unknown option `{part}` in {comment}"),
        }
    }
    Mark::Run { exit, lines }
}

/// Every `console` block of the page, with its comment.
fn blocks(page: &str) -> Vec<Block> {
    let lines: Vec<&str> = page.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() != "```console" {
            i += 1;
            continue;
        }
        let at = i + 1;
        let comment = lines[..i]
            .iter()
            .rev()
            .find(|l| !l.trim().is_empty())
            .and_then(|l| l.trim().strip_prefix("<!--").and_then(|l| l.strip_suffix("-->")))
            .unwrap_or_else(|| panic!("the console block on line {at} of docs/tutorial.md has no `<!-- test: … -->` comment above it"));
        let mut steps: Vec<Step> = Vec::new();
        i += 1;
        while i < lines.len() && lines[i].trim() != "```" {
            let line = lines[i];
            if let Some(first) = line.strip_prefix("$ ") {
                let mut command = first.to_string();
                while command.ends_with('\\') && i + 1 < lines.len() {
                    i += 1;
                    command.push('\n');
                    command.push_str(lines[i]);
                }
                steps.push(Step { command, shown: Vec::new() });
            } else {
                let step = steps.last_mut().unwrap_or_else(|| panic!("line {} of docs/tutorial.md is output before any command", i + 1));
                step.shown.push(line.to_string());
            }
            i += 1;
        }
        out.push(Block { mark: mark(comment), steps, at });
        i += 1;
    }
    out
}

struct Ran {
    code: Option<i32>,
    out: String,
}

fn sh(dir: &Path, command: &str) -> Ran {
    let bin = Path::new(env!("CARGO_BIN_EXE_highlevel")).parent().unwrap().to_path_buf();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let output = Command::new("sh").arg("-c").arg(command).current_dir(dir).env("PATH", path).output().expect("sh runs");
    Ran { code: output.status.code(), out: format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)) }
}

/// The lines shown, found in what was printed, in their order. `…` stands for lines left out.
fn holds(printed: &str, shown: &[String]) -> Result<(), String> {
    let printed: Vec<&str> = printed.lines().map(str::trim_end).collect();
    let mut from = 0;
    for want in shown.iter().map(|l| l.trim_end()).filter(|l| !l.is_empty() && l.trim() != "…") {
        match printed[from..].iter().position(|got| *got == want) {
            Some(found) => from += found + 1,
            None => return Err(format!("this line is not printed (or not in this order):\n  {want}")),
        }
    }
    Ok(())
}

fn folder() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("tutorial");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_tutorial_runs_as_written() {
    let page = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tutorial.md")).unwrap();
    let blocks = blocks(&page);
    assert!(blocks.iter().filter(|b| matches!(b.mark, Mark::Run { .. })).count() >= 8, "the page's blocks are found");
    let mut dir = folder();
    let mut played = 0;
    for block in &blocks {
        match &block.mark {
            Mark::Skip => {}
            Mark::New => {
                // `new` downloads the kit; what it leaves in highlevel/ is made here without it.
                let commands: Vec<&str> = block.steps.iter().map(|s| s.command.as_str()).collect();
                assert_eq!(commands, ["mkdir shop && cd shop", "highlevel new"], "the first block makes the app in a folder named shop");
                dir = dir.join("shop");
                fs::create_dir_all(&dir).unwrap();
                // The folder stands for the Laravel app `new` makes, as far as Highlevel looks.
                fs::write(dir.join("artisan"), "").unwrap();
                for command in ["highlevel init", "highlevel add api v1", "highlevel add ui", "highlevel apply"] {
                    let ran = sh(&dir, command);
                    assert_eq!(ran.code, Some(0), "{command}:\n{}", ran.out);
                }
            }
            Mark::Run { exit, lines } => {
                for step in &block.steps {
                    if let Some(sub) = step.command.strip_prefix("cd ") {
                        dir = dir.join(sub.trim());
                        continue;
                    }
                    let ran = sh(&dir, &step.command);
                    let where_ = format!("docs/tutorial.md, the block on line {}: $ {}", block.at, step.command);
                    if let Some(exit) = exit {
                        assert_eq!(ran.code, Some(*exit), "{where_}\nexited with {:?}, where the page says {exit}:\n{}", ran.code, ran.out);
                    }
                    let shown = match lines {
                        Some(n) => step.shown.iter().take(*n).cloned().collect::<Vec<_>>(),
                        None => step.shown.clone(),
                    };
                    if let Err(e) = holds(&ran.out, &shown) {
                        panic!("{where_}\n{e}\nIt printed:\n{}", ran.out);
                    }
                    played += 1;
                }
            }
        }
    }
    assert!(played >= 20, "{played} commands played");
}

#[test]
fn the_page_is_read_as_its_last_section_says() {
    let page = "<!-- test: run exit=1 -->\n```console\n$ highlevel add x \\\n    --y\nerror\n…\nmore\n$ cd shop\n```\n\n<!-- test: skip, it needs the network -->\n```console\n$ highlevel new\n```\n";
    let found = blocks(page);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].mark, Mark::Run { exit: Some(1), lines: None });
    assert_eq!(found[0].steps[0].command, "highlevel add x \\\n    --y");
    assert_eq!(found[0].steps[0].shown, ["error", "…", "more"]);
    assert_eq!(found[0].steps[1].command, "cd shop");
    assert_eq!(found[1].mark, Mark::Skip);
    assert!(holds("a\nerror\nb\nmore\n", &found[0].steps[0].shown).is_ok());
    assert!(holds("more\nerror\n", &found[0].steps[0].shown).is_err());
    assert_eq!(mark("test: run exit=any lines=1"), Mark::Run { exit: None, lines: Some(1) });
}

#[test]
#[should_panic(expected = "has no `<!-- test: … -->` comment")]
fn a_block_without_a_comment_is_refused() {
    blocks("Some text.\n\n```console\n$ highlevel check\n```\n");
}
