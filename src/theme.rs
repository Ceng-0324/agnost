use crate::{
    config::{ResolvedSeparator, ThemeName},
    style::Color,
};

// Keep the parser's allowlist and the fields of every built-in theme identical.
macro_rules! palette {
    ($($slot:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct Palette {
            $(pub $slot: Color,)+
        }

        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        pub struct PaletteOverrides {
            $(pub $slot: Option<Color>,)+
        }

        impl PaletteOverrides {
            pub fn slot(&mut self, name: &str) -> Option<&mut Option<Color>> {
                match name {
                    $(stringify!($slot) => Some(&mut self.$slot),)+
                    _ => None,
                }
            }

            pub fn apply(&self, theme: ThemeName) -> Palette {
                let base = theme.palette();
                Palette { $($slot: self.$slot.unwrap_or(base.$slot),)+ }
            }

            pub fn iter(&self) -> impl Iterator<Item = (&'static str, Color)> {
                [$(self.$slot.map(|color| (stringify!($slot), color))),+]
                    .into_iter().flatten()
            }
        }
    };
}

palette! {
    frame_fg, prompt_ok_fg, prompt_err_fg, status_err_bg, status_err_fg,
    status_bg, status_fg, root_fg, jobs_fg, env_bg, env_fg, toolchain_bg,
    toolchain_fg, context_bg, context_fg, dir_bg, dir_fg, git_clean_bg,
    git_clean_fg, git_dirty_bg, git_dirty_fg, duration_fg, clock_fg,
}

impl ThemeName {
    pub const fn palette(self) -> &'static Palette {
        match self {
            Self::PolishDark => &POLISH_DARK,
            Self::Nord => &NORD,
            Self::Catppuccin => &CATPPUCCIN,
            Self::Solarized => &SOLARIZED,
        }
    }
}

pub const POLISH_DARK: Palette = Palette {
    frame_fg: Color::hex(0x585858, 240),
    prompt_ok_fg: Color::hex(0x5fd787, 78),
    prompt_err_fg: Color::hex(0xff5f5f, 203),
    status_err_bg: Color::hex(0xaf5f5f, 131),
    status_err_fg: Color::hex(0xeeeeee, 255),
    status_bg: Color::hex(0x303030, 236),
    status_fg: Color::hex(0xeeeeee, 255),
    root_fg: Color::hex(0xffd75f, 221),
    jobs_fg: Color::hex(0x87afd7, 110),
    env_bg: Color::hex(0x5f5f87, 60),
    env_fg: Color::hex(0xeeeeee, 255),
    toolchain_bg: Color::hex(0x005f5f, 23),
    toolchain_fg: Color::hex(0xeeeeee, 255),
    context_bg: Color::hex(0x3a3a3a, 237),
    context_fg: Color::hex(0xd0d0d0, 252),
    dir_bg: Color::hex(0x005f87, 24),
    dir_fg: Color::hex(0xeeeeee, 255),
    git_clean_bg: Color::hex(0x5faf5f, 71),
    git_clean_fg: Color::hex(0x080808, 232),
    git_dirty_bg: Color::hex(0xd7af5f, 179),
    git_dirty_fg: Color::hex(0x080808, 232),
    duration_fg: Color::hex(0xd7af5f, 179),
    clock_fg: Color::hex(0x6c6c6c, 242),
};

pub const NORD: Palette = Palette {
    frame_fg: Color::hex(0x4c566a, 60),
    prompt_ok_fg: Color::hex(0xa3be8c, 144),
    prompt_err_fg: Color::hex(0xbf616a, 131),
    status_err_bg: Color::hex(0xbf616a, 131),
    status_err_fg: Color::hex(0xeceff4, 255),
    status_bg: Color::hex(0x3b4252, 238),
    status_fg: Color::hex(0xeceff4, 255),
    root_fg: Color::hex(0xebcb8b, 222),
    jobs_fg: Color::hex(0x88c0d0, 110),
    env_bg: Color::hex(0xb48ead, 139),
    env_fg: Color::hex(0x2e3440, 236),
    toolchain_bg: Color::hex(0x8fbcbb, 109),
    toolchain_fg: Color::hex(0x2e3440, 236),
    context_bg: Color::hex(0x434c5e, 239),
    context_fg: Color::hex(0xe5e9f0, 255),
    dir_bg: Color::hex(0x5e81ac, 67),
    dir_fg: Color::hex(0xeceff4, 255),
    git_clean_bg: Color::hex(0xa3be8c, 144),
    git_clean_fg: Color::hex(0x2e3440, 236),
    git_dirty_bg: Color::hex(0xebcb8b, 222),
    git_dirty_fg: Color::hex(0x2e3440, 236),
    duration_fg: Color::hex(0xebcb8b, 222),
    clock_fg: Color::hex(0x81a1c1, 110),
};

pub const CATPPUCCIN: Palette = Palette {
    frame_fg: Color::hex(0x585b70, 60),
    prompt_ok_fg: Color::hex(0xa6e3a1, 151),
    prompt_err_fg: Color::hex(0xf38ba8, 211),
    status_err_bg: Color::hex(0xf38ba8, 211),
    status_err_fg: Color::hex(0x1e1e2e, 235),
    status_bg: Color::hex(0x313244, 236),
    status_fg: Color::hex(0xcdd6f4, 189),
    root_fg: Color::hex(0xf9e2af, 223),
    jobs_fg: Color::hex(0x89dceb, 117),
    env_bg: Color::hex(0xcba6f7, 183),
    env_fg: Color::hex(0x1e1e2e, 235),
    toolchain_bg: Color::hex(0x94e2d5, 116),
    toolchain_fg: Color::hex(0x1e1e2e, 235),
    context_bg: Color::hex(0x45475a, 239),
    context_fg: Color::hex(0xcdd6f4, 189),
    dir_bg: Color::hex(0x89b4fa, 111),
    dir_fg: Color::hex(0x1e1e2e, 235),
    git_clean_bg: Color::hex(0xa6e3a1, 151),
    git_clean_fg: Color::hex(0x1e1e2e, 235),
    git_dirty_bg: Color::hex(0xf9e2af, 223),
    git_dirty_fg: Color::hex(0x1e1e2e, 235),
    duration_fg: Color::hex(0xf9e2af, 223),
    clock_fg: Color::hex(0x9399b2, 103),
};

pub const SOLARIZED: Palette = Palette {
    frame_fg: Color::hex(0x586e75, 66),
    prompt_ok_fg: Color::hex(0x859900, 100),
    prompt_err_fg: Color::hex(0xdc322f, 160),
    status_err_bg: Color::hex(0xdc322f, 160),
    status_err_fg: Color::hex(0xfdf6e3, 230),
    status_bg: Color::hex(0x073642, 23),
    status_fg: Color::hex(0xeee8d5, 254),
    root_fg: Color::hex(0xb58900, 136),
    jobs_fg: Color::hex(0x2aa198, 37),
    env_bg: Color::hex(0x6c71c4, 61),
    env_fg: Color::hex(0xfdf6e3, 230),
    toolchain_bg: Color::hex(0x2aa198, 37),
    toolchain_fg: Color::hex(0x002b36, 235),
    context_bg: Color::hex(0x002b36, 235),
    context_fg: Color::hex(0x93a1a1, 109),
    dir_bg: Color::hex(0x268bd2, 32),
    dir_fg: Color::hex(0xfdf6e3, 230),
    git_clean_bg: Color::hex(0x859900, 100),
    git_clean_fg: Color::hex(0x002b36, 235),
    git_dirty_bg: Color::hex(0xb58900, 136),
    git_dirty_fg: Color::hex(0x002b36, 235),
    duration_fg: Color::hex(0xb58900, 136),
    clock_fg: Color::hex(0x839496, 102),
};

#[derive(Debug, Clone, Copy)]
pub struct GlyphSet {
    pub open: &'static str,
    pub diff_bg: &'static str,
    pub same_bg: &'static str,
    pub close: &'static str,
    pub top: &'static str,
    pub bottom: &'static str,
    pub prompt: &'static str,
    pub error: &'static str,
    pub root: &'static str,
    pub jobs: &'static str,
    pub branch: &'static str,
    pub tag: &'static str,
    pub detached: &'static str,
    pub ahead: &'static str,
    pub behind: &'static str,
    pub dirty: &'static str,
    pub staged: &'static str,
    pub divider: &'static str,
    pub ellipsis: &'static str,
}

impl ResolvedSeparator {
    pub const fn glyphs(self) -> &'static GlyphSet {
        match self {
            Self::Sharp => &SHARP,
            Self::Round => &ROUND,
            Self::Ascii => &ASCII,
        }
    }
}

pub const SHARP: GlyphSet = GlyphSet {
    open: "",
    diff_bg: "",
    same_bg: "",
    close: "",
    top: "╭─",
    bottom: "╰─",
    prompt: "❯",
    error: "✘",
    root: "#",
    jobs: "⚙",
    branch: "",
    tag: "◈",
    detached: "➦",
    ahead: "⇡",
    behind: "⇣",
    dirty: "±",
    staged: "✚",
    divider: "│",
    ellipsis: "…",
};
pub const ROUND: GlyphSet = GlyphSet {
    open: "",
    diff_bg: "",
    same_bg: "",
    close: "",
    ..SHARP
};
pub const ASCII: GlyphSet = GlyphSet {
    open: "[",
    diff_bg: ">",
    same_bg: "|",
    close: ">",
    top: "+-",
    bottom: "'-",
    prompt: ">",
    error: "x",
    root: "#",
    jobs: "*",
    branch: "@",
    tag: "tag:",
    detached: "#",
    ahead: "^",
    behind: "v",
    dirty: "*",
    staged: "+",
    divider: "|",
    ellipsis: "...",
};
