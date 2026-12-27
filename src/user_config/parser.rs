//! Schema-directed TOML subset. Only arrays may cross a line boundary; `#`
//! starts a comment only between tokens, never while reading a string.
use std::{collections::HashSet, io, path::Path, str::Lines};

use clap::ValueEnum;

use super::UserConfig;
use crate::style::Color;

pub(super) fn parse(path: &Path, text: &str) -> io::Result<UserConfig> {
    let mut parser = Parser {
        lines: text.lines(),
        line: 0,
        rest: "",
    };
    parser.document().map_err(|message| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}:{}: {message}", path.display(), parser.line),
        )
    })
}

struct Parser<'a> {
    lines: Lines<'a>,
    line: usize,
    rest: &'a str,
}

impl<'a> Parser<'a> {
    fn blank(&self) -> bool {
        self.rest.is_empty() || self.rest.starts_with('#')
    }

    fn advance(&mut self) -> Result<bool, String> {
        while let Some(line) = self.lines.next() {
            self.line += 1;
            if line.bytes().any(|b| b.is_ascii_control() && b != b'\t') {
                return Err("invalid control character".into());
            }
            self.rest = line.trim_start_matches([' ', '\t']);
            if !self.blank() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn eat(&mut self, c: char) -> bool {
        if let Some(rest) = self.rest.strip_prefix(c) {
            self.rest = rest.trim_start_matches([' ', '\t']);
            true
        } else {
            false
        }
    }

    fn key(&mut self) -> Result<&'a str, String> {
        let len = self
            .rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            .count();
        if len == 0 {
            return Err("expected a bare key or section name".into());
        }
        let (key, rest) = self.rest.split_at(len);
        self.rest = rest.trim_start_matches([' ', '\t']);
        Ok(key)
    }

    fn document(&mut self) -> Result<UserConfig, String> {
        let mut config = UserConfig::default();
        let mut section = "";
        let mut seen = HashSet::new();
        while self.advance()? {
            if self.eat('[') {
                section = self.key()?;
                if !self.eat(']') {
                    return Err("expected ']' after section name".into());
                }
                if !matches!(section, "dir" | "toolchains" | "palette") {
                    return Err(format!("unknown section [{section}]"));
                }
                if !seen.insert((section, "")) {
                    return Err(format!("duplicate section [{section}]"));
                }
            } else {
                let key = self.key()?;
                if !self.eat('=') {
                    return Err(format!("expected '=' after {key}"));
                }
                if !seen.insert((section, key)) {
                    return Err(format!("duplicate key '{key}'"));
                }
                self.assign(&mut config, section, key)
                    .map_err(|e| format!("{key}: {e}"))?;
            }
            if !self.blank() {
                return Err("unexpected trailing characters".into());
            }
        }
        Ok(config)
    }

    fn assign(&mut self, c: &mut UserConfig, section: &str, key: &str) -> Result<(), String> {
        match (section, key) {
            ("", "theme") => c.theme = self.choice()?,
            ("", "separator") => c.separator = self.choice()?,
            ("", "color_mode") => c.color_mode = self.choice()?,
            ("", "layout") => c.layout = self.choice()?,
            ("", "sync") => c.sync = self.boolean()?,
            ("", "transient") => c.transient = self.boolean()?,
            ("", "show_conda_base") => c.show_conda_base = self.boolean()?,
            ("", "show_time") => c.show_time = self.boolean()?,
            ("", "threshold_ms") => c.threshold_ms = self.number()?,
            ("", "git_timeout_ms") => c.git_timeout_ms = self.number()?,
            ("", "segments") => c.segments = self.array()?,
            ("dir", "max_depth") => c.dir.max_depth = self.depth()?,
            ("dir", "truncate_to") => c.dir.truncate_to = self.depth()?,
            ("dir", "compact_to") => c.dir.compact_to = self.depth()?,
            ("toolchains", "enabled") => c.toolchains.enabled = self.boolean()?,
            ("toolchains", "detect") => c.toolchains.detect = self.array()?,
            ("toolchains", "timeout_ms") => c.toolchains.timeout_ms = self.number()?,
            ("palette", _) => {
                let slot = c.palette.slot(key).ok_or("unknown palette key")?;
                *slot = Some(Color::from_hex(self.string()?).ok_or("expected #RRGGBB")?);
            }
            ("", _) => return Err("unknown top-level key".into()),
            _ => return Err(format!("unknown key in [{section}]")),
        }
        Ok(())
    }

    fn scalar(&mut self) -> &'a str {
        let end = self.rest.find([' ', '\t', '#']).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest.trim_start_matches([' ', '\t']);
        word
    }

    fn boolean(&mut self) -> Result<bool, String> {
        self.scalar()
            .parse()
            .map_err(|_| "expected true or false".into())
    }

    fn number(&mut self) -> Result<u64, String> {
        let text = self.scalar();
        if (text.len() > 1 && text.starts_with('0')) || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err("expected unsigned decimal integer without leading zeros".into());
        }
        text.parse()
            .map_err(|_| "expected unsigned 64-bit integer".into())
    }

    fn depth(&mut self) -> Result<usize, String> {
        usize::try_from(self.number()?)
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| "expected positive component count fitting usize".into())
    }

    fn string(&mut self) -> Result<&'a str, String> {
        let Some(quote @ ('\'' | '"')) = self.rest.chars().next() else {
            return Err("expected quoted string".into());
        };
        let (value, rest) = self.rest[1..]
            .split_once(quote)
            .ok_or("unterminated string")?;
        // All schema strings are fixed names or hex colors; no escapes needed.
        if quote == '"' && value.contains('\\') {
            return Err("string escapes are not supported".into());
        }
        self.rest = rest.trim_start_matches([' ', '\t']);
        Ok(value)
    }

    fn choice<T: ValueEnum>(&mut self) -> Result<T, String> {
        let value = self.string()?;
        T::from_str(value, false).map_err(|_| format!("invalid value {value:?}"))
    }

    fn array<T>(&mut self) -> Result<Vec<T>, String>
    where
        T: ValueEnum + PartialEq,
    {
        if !self.eat('[') {
            return Err("expected array of strings".into());
        }
        let start = self.line;
        let mut items = Vec::new();
        let mut need_comma = false;
        loop {
            if self.blank() && !self.advance()? {
                return Err(format!("unterminated array opened on line {start}"));
            }
            if self.eat(']') {
                return Ok(items);
            }
            if need_comma {
                if !self.eat(',') {
                    return Err("expected ',' or ']'".into());
                }
                need_comma = false;
            } else {
                let item = self.choice()?;
                if !items.contains(&item) {
                    items.push(item);
                }
                need_comma = true;
            }
        }
    }
}
