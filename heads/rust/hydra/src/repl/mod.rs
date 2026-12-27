mod session;
mod value;

use anyhow::{Result, anyhow, ensure};
use rustyline::{
    Context, Editor, Helper, completion::Completer, error::ReadlineError, highlight::Highlighter,
    hint::Hinter, history::MemHistory, validate::Validator,
};
pub use session::Console;
pub use value::show;
pub type Resolver = fn(&std::path::Path, &[String]) -> Result<Vec<String>>;
use std::io::{self, BufRead, IsTerminal, Write};

const HELP: &str = "\
repl [MODULE ...]
  Enter a Hydra expression, term, type or import. Try add 20 22.
  :let NAME = EXPR       Define a local term
  :type EXPR             Show the inferred type without evaluating
  :eval EXPR             Evaluate a pure expression
  :time EXPR             Measure the whole request
  :load MODULE [as A]    Load a workspace module and its dependencies
  :imports               Show current imports
  :browse [MODULE]       List declarations (default is local)
  :test [MODULE]         Run test terms returning (actual, expected)
  :reload                Recheck imports and local declarations
  :reset                 Clear imports and declarations
  :{                     Start a multiline block, finish with :}
  :help                  Show this help
  :quit                  End this session";

impl Helper for Console {}
impl Validator for Console {}
impl Highlighter for Console {}
impl Hinter for Console {
    type Hint = String;
}
impl Completer for Console {
    type Candidate = String;
    fn complete(
        &self,
        line: &str,
        pos: usize,
        _: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<String>)> {
        let word = line[..pos]
            .rsplit(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '_' | ':'))
            .next()
            .unwrap_or("");
        let mut hits = if word.starts_with(':') {
            HELP.lines()
                .filter_map(|line| line.split_whitespace().next())
                .filter(|s| s.starts_with(word))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        } else if word.is_empty() {
            vec![]
        } else {
            self.completions()
                .into_iter()
                .filter(|s| s.starts_with(word))
                .collect()
        };
        hits.sort();
        hits.dedup();
        Ok((pos - word.len(), hits))
    }
}

pub fn run(modules: &[String], resolve: Resolver, client: fn(Console) -> Result<()>) -> Result<()> {
    if matches!(modules, [op] if op == "--help" || op == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let modules = modules.to_vec();
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || client(Console::new(&modules, resolve)?))?
        .join()
        .map_err(|_| anyhow!("Hydra REPL stopped unexpectedly"))?
}

pub fn interact(console: Console, name: &str) -> Result<()> {
    interact_with(console, name, Console::submit)
}

/// Embedders can extend the command set without duplicating the editor or input loop.
pub fn interact_with(
    console: Console,
    name: &str,
    submit: impl Fn(&mut Console, &str) -> Result<String>,
) -> Result<()> {
    let prompt = format!("{name}> ");
    let terminal = io::stdin().is_terminal() && io::stdout().is_terminal();
    let mut editor = Editor::<Console, MemHistory>::new()?;
    editor.set_helper(Some(console));
    if terminal {
        println!("{name} · native REPL    :help for commands    :quit to exit");
    }
    let mut block: Option<String> = None;
    let mut failed = false;
    loop {
        let line = if terminal {
            match editor.readline(if block.is_some() { "  ...> " } else { &prompt }) {
                Ok(line) => line,
                Err(ReadlineError::Interrupted) => {
                    block = None;
                    continue;
                }
                Err(ReadlineError::Eof) => break,
                Err(error) => return Err(error.into()),
            }
        } else {
            let mut line = String::new();
            if io::stdin().lock().read_line(&mut line)? == 0 {
                break;
            }
            line
        };
        let input = match (block.as_mut(), line.trim()) {
            (Some(_), ":}") => block.take().unwrap(),
            (Some(text), _) => {
                text.push_str(line.trim_end());
                text.push('\n');
                continue;
            }
            (None, ":{") => {
                block = Some(String::new());
                continue;
            }
            (None, ":quit" | ":q") => break,
            (None, _) => line,
        };
        let input = input.trim();
        if input.is_empty() || input.lines().all(|s| s.trim_start().starts_with('#')) {
            continue;
        }
        if terminal {
            editor.add_history_entry(input)?;
        }
        let console = editor
            .helper_mut()
            .ok_or_else(|| anyhow!("missing REPL session"))?;
        match submit(console, input) {
            Ok(answer) => {
                println!("{answer}");
                io::stdout().flush()?;
            }
            Err(e) => {
                eprintln!("Error: {e:#}");
                failed = true;
            }
        }
    }
    ensure!(block.is_none(), "unfinished block, expected :}}");
    ensure!(terminal || !failed, "one or more REPL inputs failed");
    Ok(())
}
