use std::{
    borrow::Cow,
    fmt::{self, Write},
};

use crate::config::{ResolvedColorMode, ShellTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub rgb: (u8, u8, u8),
    pub ansi256: u8,
}

impl Color {
    pub const fn new(rgb: (u8, u8, u8), ansi256: u8) -> Self {
        Self { rgb, ansi256 }
    }

    pub const fn hex(rgb: u32, ansi256: u8) -> Self {
        Self::new(((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8), ansi256)
    }

    /// The first 16 colors are terminal-defined. Break ties by lower index.
    pub fn from_hex(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let (r, g, b) = Self::hex(u32::from_str_radix(hex, 16).ok()?, 0).rgb;
        let distance = |x, y, z| {
            u32::from(r.abs_diff(x)).pow(2)
                + u32::from(g.abs_diff(y)).pow(2)
                + u32::from(b.abs_diff(z)).pow(2)
        };
        // Squared Euclidean distance separates by channel on the cube.
        let levels = [0, 95, 135, 175, 215, 255];
        let nearest = |v: u8| (0..6).min_by_key(|&i| v.abs_diff(levels[i])).unwrap();
        let (i, j, k) = (nearest(r), nearest(g), nearest(b));
        let mut best = distance(levels[i], levels[j], levels[k]);
        let mut index = (16 + 36 * i + 6 * j + k) as u8;
        for n in 0..24 {
            let gray = 8 + 10 * n;
            let d = distance(gray, gray, gray);
            if d < best {
                best = d;
                index = 232 + n;
            }
        }
        Some(Self::new((r, g, b), index))
    }

    pub(crate) fn matches(self, other: Self, mode: ResolvedColorMode) -> bool {
        match mode {
            ResolvedColorMode::TrueColor => self.rgb == other.rgb,
            ResolvedColorMode::Ansi256 => self.ansi256 == other.ansi256,
        }
    }
}

/// Keep untrusted names on one line, with no embedded terminal commands.
/// Measure this representation, not the percent-escaped Zsh representation.
pub(crate) fn plain(text: &str) -> Cow<'_, str> {
    if text.contains(char::is_control) {
        Cow::Owned(text.replace(char::is_control, "?"))
    } else {
        Cow::Borrowed(text)
    }
}

/// Keep trusted non-printing markers separate from sanitized literal text.
pub(crate) struct Writer {
    output: String,
    mode: ResolvedColorMode,
    shell: ShellTarget,
}

impl Writer {
    pub fn new(mode: ResolvedColorMode, shell: ShellTarget) -> Self {
        Self {
            output: String::new(),
            mode,
            shell,
        }
    }

    fn sgr(&mut self, params: fmt::Arguments<'_>) {
        match self.shell {
            ShellTarget::Zsh => write!(self.output, "%{{\x1b[{params}m%}}"),
            ShellTarget::Bash => write!(self.output, "\x01\x1b[{params}m\x02"),
            ShellTarget::Fish | ShellTarget::Raw => write!(self.output, "\x1b[{params}m"),
        }
        .unwrap();
    }

    fn color(&mut self, channel: u8, color: Color) {
        match self.mode {
            ResolvedColorMode::TrueColor => {
                let (r, g, b) = color.rgb;
                self.sgr(format_args!("{channel};2;{r};{g};{b}"));
            }
            ResolvedColorMode::Ansi256 => self.sgr(format_args!("{channel};5;{}", color.ansi256)),
        }
    }

    pub fn fg(&mut self, color: Color) {
        self.color(38, color);
    }
    pub fn bg(&mut self, color: Color) {
        self.color(48, color);
    }
    pub fn reset(&mut self) {
        self.sgr(format_args!("0"));
    }

    pub fn text(&mut self, text: &str) {
        let text = plain(text);
        if self.shell == ShellTarget::Zsh && text.contains('%') {
            self.output.push_str(&text.replace('%', "%%"));
        } else {
            self.output.push_str(&text);
        }
    }

    pub fn spaces(&mut self, count: usize) {
        self.output.extend(std::iter::repeat_n(' ', count));
    }

    pub fn newline(&mut self) {
        self.output.push('\n');
    }
    pub fn finish(self) -> String {
        self.output
    }
}
