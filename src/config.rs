use std::{env, fmt, str::FromStr};

use clap::ValueEnum;

use crate::theme::{GlyphSet, Palette};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ThemeName {
    #[default]
    PolishDark,
    Nord,
    #[value(alias = "catppuccin-mocha")]
    Catppuccin,
    #[value(alias = "solarized-dark")]
    Solarized,
    TokyoNight,
    #[value(alias = "gruvbox-dark")]
    Gruvbox,
    CatppuccinLatte,
    SolarizedLight,
}

impl ThemeName {
    pub const fn is_light(self) -> bool {
        matches!(self, Self::CatppuccinLatte | Self::SolarizedLight)
    }
}

impl FromStr for ThemeName {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        <Self as ValueEnum>::from_str(name, false)
    }
}

impl fmt::Display for ThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_possible_value().unwrap().get_name())
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SeparatorStyle {
    #[default]
    Auto,
    Sharp,
    Round,
    Ascii,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedSeparator {
    Sharp,
    Round,
    Ascii,
}

impl SeparatorStyle {
    pub(crate) fn ascii_requested(value: &str) -> bool {
        value == "1" || value.eq_ignore_ascii_case("true")
    }

    pub fn resolve(self) -> ResolvedSeparator {
        self.resolve_with(
            env::var("TERM").as_deref().unwrap_or_default(),
            env::var("AGNOST_ASCII").as_deref().unwrap_or_default(),
        )
    }

    pub fn resolve_with(self, term: &str, ascii: &str) -> ResolvedSeparator {
        match self {
            Self::Auto if matches!(term, "linux" | "dumb") || Self::ascii_requested(ascii) => {
                ResolvedSeparator::Ascii
            }
            Self::Sharp | Self::Auto => ResolvedSeparator::Sharp,
            Self::Round => ResolvedSeparator::Round,
            Self::Ascii => ResolvedSeparator::Ascii,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorMode {
    #[default]
    Auto,
    #[value(name = "truecolor", alias = "true-color")]
    TrueColor,
    Ansi256,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedColorMode {
    TrueColor,
    Ansi256,
}

impl ColorMode {
    pub fn resolve(self) -> ResolvedColorMode {
        self.resolve_with(env::var("COLORTERM").as_deref().unwrap_or_default())
    }

    pub fn resolve_with(self, colorterm: &str) -> ResolvedColorMode {
        match self {
            Self::TrueColor => ResolvedColorMode::TrueColor,
            Self::Ansi256 => ResolvedColorMode::Ansi256,
            Self::Auto => {
                let hint = colorterm.to_ascii_lowercase();
                if hint.contains("truecolor") || hint.contains("24bit") {
                    ResolvedColorMode::TrueColor
                } else {
                    ResolvedColorMode::Ansi256
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShellTarget {
    Zsh,
    Bash,
    Fish,
    Raw,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LayoutMode {
    #[default]
    TwoLine,
    SingleLine,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions<'a> {
    pub palette: &'a Palette,
    pub glyphs: &'a GlyphSet,
    pub color_mode: ResolvedColorMode,
    pub shell: ShellTarget,
    pub layout: LayoutMode,
}
