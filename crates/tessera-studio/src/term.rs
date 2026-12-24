//! Colours for the terminal tools (`doctor`, `bench`): ANSI codes, only when the output is a terminal
//! that takes them. `NO_COLOR` (any value) turns them off, `CLICOLOR_FORCE` turns them on.

use std::io::IsTerminal;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Green,
    Yellow,
    Red,
    Cyan,
    Dim,
    Bold,
}

/// Whether to colour what goes to stdout.
pub fn use_color() -> bool {
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if std::env::var_os("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0") {
        return true;
    }
    // Windows consoles only take ANSI in a modern terminal.
    std::io::stdout().is_terminal() && (cfg!(not(windows)) || std::env::var_os("WT_SESSION").is_some())
}

/// `text` in `color` when `on`, else unchanged.
pub fn paint(on: bool, color: Color, text: &str) -> String {
    if !on {
        return text.to_string();
    }
    let code = match color {
        Color::Green => "32",
        Color::Yellow => "33",
        Color::Red => "31;1",
        Color::Cyan => "36",
        Color::Dim => "2",
        Color::Bold => "1",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_is_only_added_when_asked() {
        assert_eq!(paint(false, Color::Red, "x"), "x");
        assert_eq!(paint(true, Color::Green, "x"), "\x1b[32mx\x1b[0m");
    }
}
