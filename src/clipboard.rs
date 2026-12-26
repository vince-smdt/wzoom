//! Copies text by passing it to an external command, such as `wl-copy`, on stdin.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::thread;

use anyhow::{Context, Result};

/// Sends `text` to the command without waiting for it to finish. Prints an error if it fails later.
pub fn copy(command: &[String], text: &str) -> Result<()> {
    let mut process = start(command, text)?;
    let name = command.join(" ");
    thread::spawn(move || match process.wait() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("Error: `{name}` failed: {status}"),
        Err(error) => eprintln!("Error: could not wait for `{name}`: {error}"),
    });
    Ok(())
}

fn start(command: &[String], text: &str) -> Result<Child> {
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
    Ok(process)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn command(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn passes_the_text_on_stdin() {
        let check = command(&["sh", "-c", r##"test "$(cat)" = "#1e1e2e""##]);

        assert!(start(&check, "#1e1e2e").unwrap().wait().unwrap().success());
        assert!(!start(&check, "#ffffff").unwrap().wait().unwrap().success());
    }

    #[test]
    fn does_not_wait_for_the_command_to_finish() {
        let start = Instant::now();

        copy(&command(&["sleep", "2"]), "text").unwrap();

        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn reports_a_missing_program() {
        let error = copy(&command(&["wzoom-no-such-program"]), "text").unwrap_err();

        assert_eq!(error.to_string(), "could not run `wzoom-no-such-program`");
    }
}
