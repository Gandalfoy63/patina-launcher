//! Windows command lines: a process gets one string, which the C runtime
//! (and `CommandLineToArgvW`) splits back into arguments. Quoting follows
//! those rules, so every argument arrives exactly as given. Works on UTF-16
//! units, so it is the same on every platform and tested on all of them.

const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;
const SPACE: u16 = b' ' as u16;
const TAB: u16 = b'\t' as u16;
const NEWLINE: u16 = b'\n' as u16;
const VERTICAL_TAB: u16 = 0x0b;

fn needs_quotes(argument: &[u16]) -> bool {
    argument.is_empty()
        || argument
            .iter()
            .any(|unit| matches!(*unit, SPACE | TAB | NEWLINE | VERTICAL_TAB | QUOTE))
}

/// Appends one argument, quoted when it must be.
fn push_argument(line: &mut Vec<u16>, argument: &[u16]) {
    if !needs_quotes(argument) {
        line.extend_from_slice(argument);
        return;
    }
    line.push(QUOTE);
    let mut backslashes = 0;
    for &unit in argument {
        match unit {
            BACKSLASH => backslashes += 1,
            QUOTE => {
                // Backslashes before a quote are doubled, and the quote escaped.
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2 + 1));
                line.push(QUOTE);
                backslashes = 0;
            }
            _ => {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                line.push(unit);
                backslashes = 0;
            }
        }
    }
    // Backslashes before the closing quote are doubled so it stays a quote.
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    line.push(QUOTE);
}

/// The command line for `program` and `arguments`, without the final NUL.
pub fn join(program: &[u16], arguments: &[Vec<u16>]) -> Vec<u16> {
    let mut line = Vec::new();
    push_argument(&mut line, program);
    for argument in arguments {
        line.push(SPACE);
        push_argument(&mut line, argument);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn line(program: &str, arguments: &[&str]) -> String {
        let arguments: Vec<Vec<u16>> = arguments.iter().map(|argument| units(argument)).collect();
        String::from_utf16(&join(&units(program), &arguments)).unwrap()
    }

    #[test]
    fn plain_arguments_stay_as_they_are() {
        assert_eq!(
            line(r"C:\Games\game.exe", &["-windowed", "/x"]),
            r"C:\Games\game.exe -windowed /x"
        );
    }

    #[test]
    fn spaces_quotes_and_backslashes_survive() {
        assert_eq!(
            line(
                r"C:\Program Files\Game\game.exe",
                &["", "a b", r#"say "hi""#, r"C:\dir with space\"]
            ),
            r#""C:\Program Files\Game\game.exe" "" "a b" "say \"hi\"" "C:\dir with space\\""#
        );
        assert_eq!(line("x", &[r#"a\"b"#]), r#"x "a\\\"b""#);
        assert_eq!(
            line("x", &[r"a\\b"]),
            r"x a\\b",
            "backslashes alone are literal"
        );
    }
}
