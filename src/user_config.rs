//! Optional, bounded Unix configuration. File parsing is independent of the
//! environment so callers can apply overrides before materializing a palette.
mod parser;

use std::{
    env,
    fmt::Write,
    fs::{self, OpenOptions},
    io::{self, Read, Write as _},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use clap::ValueEnum;

use crate::{
    config::{ColorMode, LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
    segment::SegmentKind,
    theme::{Palette, PaletteOverrides},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirConfig {
    pub max_depth: usize,
    pub truncate_to: usize,
    pub compact_to: usize,
}

impl Default for DirConfig {
    fn default() -> Self {
        Self {
            max_depth: 4,
            truncate_to: 3,
            compact_to: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Toolchain {
    Rust,
    Node,
    Go,
}

impl Toolchain {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "rs",
            Self::Node => "node",
            Self::Go => "go",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainConfig {
    pub enabled: bool,
    pub detect: Vec<Toolchain>,
    pub timeout_ms: u64,
}

impl Default for ToolchainConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            detect: Toolchain::value_variants().to_vec(),
            timeout_ms: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserConfig {
    pub loaded_path: Option<PathBuf>,
    pub theme: ThemeName,
    pub separator: SeparatorStyle,
    pub color_mode: ColorMode,
    pub layout: LayoutMode,
    pub sync: bool,
    pub transient: bool,
    pub show_conda_base: bool,
    pub show_time: bool,
    pub threshold_ms: u64,
    pub git_timeout_ms: u64,
    pub segments: Vec<SegmentKind>,
    pub dir: DirConfig,
    pub toolchains: ToolchainConfig,
    pub palette: PaletteOverrides,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            loaded_path: None,
            theme: ThemeName::default(),
            separator: SeparatorStyle::default(),
            color_mode: ColorMode::default(),
            layout: LayoutMode::default(),
            sync: false,
            transient: false,
            show_conda_base: true,
            show_time: true,
            threshold_ms: 2000,
            git_timeout_ms: 150,
            segments: SegmentKind::value_variants().to_vec(),
            dir: DirConfig::default(),
            toolchains: ToolchainConfig::default(),
            palette: PaletteOverrides::default(),
        }
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    env::var_os(key).filter(|v| !v.is_empty()).map(Into::into)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Required,
    Optional,
    Edit,
}

fn config_path(explicit: Option<&Path>) -> Option<(PathBuf, Access)> {
    if let Some(path) = explicit
        .map(Path::to_owned)
        .or_else(|| env_path("AGNOST_CONFIG"))
    {
        return Some((path, Access::Required));
    }
    let base = env_path("XDG_CONFIG_HOME")
        .or_else(|| env_path("HOME").map(|home| home.join(".config")))?;
    Some((base.join("agnost/config.toml"), Access::Optional))
}

fn open_config(path: &Path, access: Access) -> io::Result<(fs::File, u64)> {
    let flags = if access == Access::Edit {
        libc::O_NOFOLLOW
    } else {
        0
    };
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | flags)
        .open(path)
        .map_err(|e| {
            if access == Access::Edit && e.raw_os_error() == Some(libc::ELOOP) {
                io::Error::other("refusing to edit a symlinked configuration")
            } else {
                e
            }
        })?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("config must be a regular file"));
    }
    Ok((file, meta.len()))
}

fn read_file((file, len): (fs::File, u64)) -> io::Result<Vec<u8>> {
    const LIMIT: u64 = 256 * 1024;
    let too_large = || io::Error::other("config exceeds 256 KiB");
    if len > LIMIT {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(len as usize);
    // Also bound a file that grows after fstat or reports a misleading size.
    if file.take(LIMIT + 1).read_to_end(&mut bytes)? as u64 > LIMIT {
        return Err(too_large());
    }
    Ok(bytes)
}

impl UserConfig {
    pub fn parse(path: &Path, text: &str) -> io::Result<Self> {
        let mut config = parser::parse(path, text)?;
        config.loaded_path = Some(path.to_owned());
        Ok(config)
    }

    /// Discover and validate the file before applying any setting overrides.
    pub fn load(explicit: Option<&Path>) -> io::Result<Self> {
        let Some((path, access)) = config_path(explicit) else {
            return Ok(Self::default());
        };
        Self::read(&path, access)
    }

    /// Only the editor may start with a missing explicit file. Do not create
    /// anything until the user confirms the save.
    pub fn load_for_edit(explicit: Option<&Path>) -> io::Result<(Self, PathBuf)> {
        let (path, _) = config_path(explicit)
            .ok_or_else(|| io::Error::other("no config path; set HOME or pass --config"))?;
        Ok((Self::read(&path, Access::Edit)?, path))
    }

    fn read(path: &Path, access: Access) -> io::Result<Self> {
        let bytes = match open_config(path, access).and_then(read_file) {
            Ok(bytes) => bytes,
            Err(e) if access != Access::Required && e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
        };
        let text = std::str::from_utf8(&bytes).map_err(|err| {
            let line = 1 + bytes[..err.valid_up_to()]
                .iter()
                .filter(|&&b| b == b'\n')
                .count();
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}:{line}: invalid UTF-8", path.display()),
            )
        })?;
        Self::parse(path, text)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("invalid config path"))?;
        fs::create_dir_all(parent)?;
        let text = self.to_toml();
        for n in 0..64 {
            let temp = parent.join(format!(".agnost-{}-{n}.tmp", std::process::id()));
            if temp == path {
                continue;
            }
            let mut file = match OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&temp)
            {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let result = (|| {
                file.write_all(text.as_bytes())?;
                file.sync_all()?;
                // Recheck even if the file was absent at startup. rename
                // replaces the entry itself, never a symlink's referent.
                if let Err(e) = open_config(path, Access::Edit)
                    && e.kind() != io::ErrorKind::NotFound
                {
                    return Err(e);
                }
                fs::rename(&temp, path)
            })();
            if result.is_err() {
                let _ = fs::remove_file(temp);
            }
            return result;
        }
        Err(io::Error::other("cannot allocate temporary config file"))
    }

    pub fn apply_env(&mut self) {
        if let Some(theme) = env::var("AGNOST_THEME").ok().and_then(|s| s.parse().ok()) {
            self.theme = theme;
        }
        if env::var("AGNOST_ASCII").is_ok_and(|s| SeparatorStyle::ascii_requested(&s)) {
            self.separator = SeparatorStyle::Ascii;
        }
    }

    pub fn options<'a>(&self, palette: &'a Palette, shell: ShellTarget) -> RenderOptions<'a> {
        RenderOptions {
            palette,
            glyphs: self.separator.resolve().glyphs(),
            color_mode: self.color_mode.resolve(),
            layout: self.layout,
            shell,
        }
    }

    pub fn source(&self) -> String {
        self.loaded_path.as_deref().map_or_else(
            || "(none — using defaults)".into(),
            |p| p.to_string_lossy().replace(char::is_control, "?"),
        )
    }

    /// Both `config default` and `config check` use the actual typed settings.
    pub fn to_toml(&self) -> String {
        fn name(v: &impl ValueEnum) -> String {
            v.to_possible_value().unwrap().get_name().to_owned()
        }
        fn array(values: &[impl ValueEnum]) -> String {
            values
                .iter()
                .map(|v| format!("\"{}\"", name(v)))
                .collect::<Vec<_>>()
                .join(", ")
        }
        let mut out = format!(
            r##"# agnost — CLI switches override environment variables and this file.
# Themes: {}
theme = "{}"
separator = "{}"  # auto, sharp, round, ascii
color_mode = "{}"  # auto, truecolor, ansi256
layout = "{}"  # two-line, single-line
sync = {}  # wait for Full instead of async refresh (read by init zsh)
transient = {}  # fold submitted commands in Zsh
show_conda_base = {}
show_time = {}
threshold_ms = {}  # minimum elapsed time to show
git_timeout_ms = {}  # 0 skips Git subprocesses

# Left to right. Remove a name to skip collection; first occurrence wins.
segments = [{}]

[dir]
max_depth = {}  # count ~ or / as one component
truncate_to = {}  # keep this many trailing components on deep paths
compact_to = {}  # keep this many on narrow terminals

[toolchains]
# Opt in to cached project versions. All probes share timeout_ms.
enabled = {}
detect = [{}]
timeout_ms = {}

[palette]
# Override individual theme colors with "#RRGGBB" (automatic ANSI fallback).
# dir_bg = "#005f87"
# toolchain_bg = "#3b4252"
# toolchain_fg = "#eceff4"
"##,
            ThemeName::value_variants()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            self.theme,
            name(&self.separator),
            name(&self.color_mode),
            name(&self.layout),
            self.sync,
            self.transient,
            self.show_conda_base,
            self.show_time,
            self.threshold_ms,
            self.git_timeout_ms,
            array(&self.segments),
            self.dir.max_depth,
            self.dir.truncate_to,
            self.dir.compact_to,
            self.toolchains.enabled,
            array(&self.toolchains.detect),
            self.toolchains.timeout_ms
        );
        for (key, color) in self.palette.iter() {
            let (r, g, b) = color.rgb;
            writeln!(out, "{key} = \"#{r:02x}{g:02x}{b:02x}\"").unwrap();
        }
        out
    }
}
