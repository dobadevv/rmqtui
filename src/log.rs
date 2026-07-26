use std::fs::OpenOptions;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// Append one line to `rmqtui.log`. Best-effort: a failed write is swallowed so
/// logging can never take down the TUI. This is the only debug channel while the
/// alternate screen is active — `println!` corrupts the display (PLAN.md §8.2).
pub fn line(message: &str) {
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("rmqtui.log")
    {
        let _ = file.write_all(format_line(message).as_bytes());
    }
}

/// Format one log line: a seconds-since-epoch prefix plus the message and a
/// newline. Kept separate from the file write so it can be unit-tested.
fn format_line(message: &str) -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format!("[{seconds}] {message}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_a_line_with_trailing_newline() {
        let formatted = format_line("hello");
        assert!(formatted.ends_with("hello\n"), "got: {formatted:?}");
        // A timestamp prefix means the message is not at the very start.
        assert!(formatted.len() > "hello\n".len());
    }
}
