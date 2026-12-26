//! Copies text by passing it to an external command, such as `wl-copy`, on stdin.

use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};

pub fn copy(command: &[String], text: &str) -> Result<()> {
    let (program, arguments) = command.split_first().context("the copy command is empty")?;
    let mut process = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| format!("could not run `{program}`"))?;

    if let Some(mut stdin) = process.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .with_context(|| format!("could not send the text to `{program}`"))?;
    }
    let status = process
        .wait()
        .with_context(|| format!("could not wait for `{program}`"))?;
    ensure!(status.success(), "`{program}` failed: {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn passes_the_text_on_stdin() {
        let check = command(&["sh", "-c", r##"test "$(cat)" = "#1e1e2e""##]);

        assert!(copy(&check, "#1e1e2e").is_ok());
        assert!(copy(&check, "#ffffff").is_err());
    }

    #[test]
    fn reports_a_missing_program() {
        let error = copy(&command(&["wzoom-no-such-program"]), "text").unwrap_err();

        assert_eq!(error.to_string(), "could not run `wzoom-no-such-program`");
    }
}
