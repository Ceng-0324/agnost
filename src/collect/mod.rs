//! Unix prompt collection. Only live Git runs on a worker; all text is still plain IR.
mod context;
mod dir;
mod env;
mod git;
mod process;
mod status;
mod toolchain;

use std::{
    fs::OpenOptions,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use crate::{
    config::RenderOptions,
    render::RightPromptInfo,
    segment::{Segment, SegmentKind},
    user_config::{DirConfig, ToolchainConfig, UserConfig},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CollectMode {
    #[default]
    Full,
    /// Filesystem and snapshot reads only, never launch a command.
    Fast,
    /// One live studio pass without creating or publishing disk snapshots.
    Preview,
}

/// A single prompt's inputs. Use `from_process` for live metadata, then supply
/// the shell's exit code, job count and command duration. For fixtures, use
/// `Default` with an absolute `cwd` and an explicit clock or `show_time = false`.
#[derive(Debug, Clone)]
pub struct CollectInput {
    pub mode: CollectMode,
    pub cache_dir: PathBuf,
    pub segments: Vec<SegmentKind>,
    pub dir: DirConfig,
    pub toolchains: ToolchainConfig,
    pub cwd: PathBuf,
    pub home_dir: Option<PathBuf>,
    pub exit_code: i32,
    pub jobs: usize,
    pub is_root: bool,
    pub user: String,
    pub hostname: String,
    pub default_user: Option<String>,
    pub is_ssh: bool,
    pub conda_default_env: Option<String>,
    pub virtual_env: Option<String>,
    pub show_conda_base: bool,
    pub duration_ms: Option<u64>,
    pub threshold_ms: u64,
    pub show_time: bool,
    /// Optional HH:MM override. Otherwise read the local clock at collection time.
    pub clock: Option<String>,
    pub git_program: PathBuf,
    pub git_timeout: Duration,
    pub disable_untracked_files_dirty: bool,
}

impl Default for CollectInput {
    fn default() -> Self {
        Self::with_config(UserConfig::default())
    }
}

impl CollectInput {
    pub fn with_config(config: UserConfig) -> Self {
        Self {
            mode: CollectMode::Full,
            cache_dir: crate::cache::root(),
            segments: config.segments,
            dir: config.dir,
            toolchains: config.toolchains,
            cwd: "/".into(),
            home_dir: None,
            exit_code: 0,
            jobs: 0,
            is_root: false,
            user: "?".into(),
            hostname: "?".into(),
            default_user: None,
            is_ssh: false,
            conda_default_env: None,
            virtual_env: None,
            show_conda_base: config.show_conda_base,
            duration_ms: None,
            threshold_ms: config.threshold_ms,
            show_time: config.show_time,
            clock: None,
            git_program: "git".into(),
            git_timeout: Duration::from_millis(config.git_timeout_ms),
            disable_untracked_files_dirty: false,
        }
    }

    pub fn from_process() -> io::Result<Self> {
        Self::from_process_with(UserConfig::default())
    }

    pub fn from_process_with(config: UserConfig) -> io::Result<Self> {
        // SAFETY: geteuid takes no pointers and has no preconditions.
        let uid = unsafe { libc::geteuid() };
        let mut input = Self::with_config(config);
        if input.segments.contains(&SegmentKind::Dir)
            || input.segments.contains(&SegmentKind::Git)
            || input.tools_enabled()
        {
            input.cwd = std::env::current_dir()?;
        }
        if input.segments.contains(&SegmentKind::Dir) || input.tools_enabled() {
            input.home_dir = std::env::var_os("HOME")
                .filter(|s| !s.is_empty())
                .map(Into::into);
        }
        if input.segments.contains(&SegmentKind::Git) {
            input.git_program = std::env::var_os("AGNOST_GIT_BIN")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "git".into())
                .into();
        }
        input.is_root = uid == 0;
        if input.segments.contains(&SegmentKind::Context) {
            input.hostname = context::hostname();
        }
        input.read_vars(
            |name| std::env::var(name).ok(),
            || context::username(uid).unwrap_or_else(|| uid.to_string()),
        );
        Ok(input)
    }

    fn tools_enabled(&self) -> bool {
        self.toolchains.enabled
            && self.segments.contains(&SegmentKind::Toolchain)
            && !self.toolchains.detect.is_empty()
    }

    fn read_vars(
        &mut self,
        get: impl Fn(&str) -> Option<String>,
        fallback: impl FnOnce() -> String,
    ) {
        let var = |name: &str| get(name).filter(|s| !s.is_empty());
        if self.segments.contains(&SegmentKind::Context) {
            self.user = ["USER", "LOGNAME", "USERNAME"]
                .into_iter()
                .find_map(var)
                .unwrap_or_else(fallback);
            self.default_user = var("DEFAULT_USER");
            self.is_ssh = var("SSH_CLIENT").is_some() || var("SSH_TTY").is_some();
        }
        if self.segments.contains(&SegmentKind::Env) {
            self.conda_default_env = var("CONDA_DEFAULT_ENV");
            self.virtual_env = var("VIRTUAL_ENV");
        }
        if self.segments.contains(&SegmentKind::Git) {
            self.disable_untracked_files_dirty =
                var("DISABLE_UNTRACKED_FILES_DIRTY").as_deref() == Some("true");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedPrompt {
    /// Only Fast can defer work: visible Git (even on hit), or an installed
    /// project tool without a cached version. Full never requests a retry.
    pub needs_refresh: bool,
    pub segments: Vec<Segment>,
    pub right: RightPromptInfo,
    pub last_exit_ok: bool,
}

/// Expensive and time-dependent results, independent of colors and glyphs.
/// Reuse with the same input while changing display switches in the studio.
pub struct PromptFacts {
    git: Option<git::Facts>,
    labels: Vec<String>,
    clock: Option<String>,
    needs_refresh: bool,
}

impl PromptFacts {
    pub fn capture(input: &CollectInput) -> Self {
        let tools = input.tools_enabled();
        let git_enabled = input.segments.contains(&SegmentKind::Git);
        let repo = (git_enabled || tools)
            .then(|| git::discover(&input.cwd))
            .flatten();
        let git = repo.as_ref().filter(|_| git_enabled);
        thread::scope(|scope| {
            let read_git = || git.and_then(|repo| git::capture(input, repo));
            let worker = (git.is_some() && input.mode != CollectMode::Fast)
                .then(|| thread::Builder::new().spawn_scoped(scope, read_git).ok())
                .flatten();
            let (labels, pending) = if tools {
                toolchain::capture(input, repo.as_ref().map(|r| r.root))
            } else {
                (Vec::new(), false)
            };
            let clock = if input.show_time {
                input.clock.clone().or_else(local_clock)
            } else {
                None
            };
            // Fall back to the caller if thread creation failed.
            let git = match worker {
                Some(handle) => handle.join().expect("Git collector panicked"),
                None => read_git(),
            };
            Self {
                needs_refresh: pending || (input.mode == CollectMode::Fast && git.is_some()),
                git,
                labels,
                clock,
            }
        })
    }

    pub fn materialize(&self, input: &CollectInput, opts: &RenderOptions<'_>) -> CollectedPrompt {
        use SegmentKind::*;
        let mut segments = Vec::with_capacity(input.segments.len());
        for (i, kind) in input.segments.iter().enumerate() {
            if input.segments[..i].contains(kind) {
                continue;
            }
            match kind {
                Status => segments.extend(status::segment(input, opts)),
                Env => segments.extend(env::segment(input, opts.palette)),
                Toolchain if input.toolchains.enabled => {
                    segments.extend(toolchain::segment(&self.labels, opts))
                }
                Toolchain => {}
                Context => segments.extend(context::segment(input, opts.palette)),
                Dir => segments.push(dir::segment(input, opts)),
                Git => segments.extend(self.git.as_ref().and_then(|git| git::segment(git, opts))),
            }
        }
        let right = RightPromptInfo {
            duration: input
                .duration_ms
                .filter(|&ms| ms >= input.threshold_ms)
                .map(duration),
            clock: input.show_time.then(|| self.clock.clone()).flatten(),
        };
        CollectedPrompt {
            needs_refresh: self.needs_refresh,
            segments,
            right,
            last_exit_ok: input.exit_code == 0,
        }
    }
}

pub fn collect(input: &CollectInput, opts: &RenderOptions<'_>) -> CollectedPrompt {
    PromptFacts::capture(input).materialize(input, opts)
}

// Repository metadata and version selectors are untrusted. Never wait for a
// FIFO writer; cap even regular files that grow after fstat.
fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    if file.take(limit + 1).read_to_end(&mut data)? as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(data)
}

fn local_clock() -> Option<String> {
    let mut local = std::mem::MaybeUninit::uninit();
    // SAFETY: time accepts NULL; localtime_r writes to our private tm on success.
    let local = unsafe {
        let now = libc::time(std::ptr::null_mut());
        if now == -1 || libc::localtime_r(&now, local.as_mut_ptr()).is_null() {
            return None;
        }
        local.assume_init()
    };
    Some(format!("{:02}:{:02}", local.tm_hour, local.tm_min))
}

fn duration(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{:.1}s", ms as f64 / 1000.0),
        60..3600 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {:02}m {:02}s", s / 3600, s / 60 % 60, s % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{LayoutMode, ResolvedColorMode, ShellTarget},
        segment::Span,
        theme::{ASCII, POLISH_DARK as P, SHARP},
    };

    const OPTS: RenderOptions<'static> = RenderOptions {
        palette: &P,
        glyphs: &SHARP,
        color_mode: ResolvedColorMode::Ansi256,
        shell: ShellTarget::Zsh,
        layout: LayoutMode::TwoLine,
    };

    #[test]
    fn snapshot_skips_empty_variables_and_only_falls_back_when_needed() {
        let vars = [("USER", "a"), ("LOGNAME", "b"), ("USERNAME", "c")];
        for (skip, name) in ["a", "b", "c", "passwd"].into_iter().enumerate() {
            let mut input = CollectInput::default();
            input.read_vars(
                |key| {
                    vars[skip..]
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map(|(_, v)| v.to_string())
                },
                || "passwd".into(),
            );
            assert_eq!(input.user, name);
            assert!(!input.is_ssh);
            assert!(!input.disable_untracked_files_dirty);
        }
        for ssh in ["SSH_CLIENT", "SSH_TTY"] {
            let mut input = CollectInput::default();
            input.read_vars(
                |key| {
                    Some(
                        match key {
                            "LOGNAME" => "cat",
                            "DISABLE_UNTRACKED_FILES_DIRTY" => "true",
                            k if k == ssh => "active",
                            _ => "",
                        }
                        .into(),
                    )
                },
                || panic!("unexpected password lookup"),
            );
            assert_eq!(input.user, "cat");
            assert_eq!(input.default_user, None);
            assert!(input.is_ssh && input.disable_untracked_files_dirty);
        }
    }

    #[test]
    fn status_colors_and_spacing() {
        for (exit_code, is_root, jobs, expected) in [
            (0, false, 0, ""),
            (0, true, 0, "#"),
            (0, false, 8, "⚙"),
            (0, true, 1, "# ⚙"),
            (1, false, 0, "✘ 1"),
            (127, true, 2, "✘ 127 # ⚙"),
        ] {
            let input = CollectInput {
                exit_code,
                is_root,
                jobs,
                ..Default::default()
            };
            let Some(s) = status::segment(&input, &OPTS) else {
                assert!(expected.is_empty());
                continue;
            };
            assert_eq!(
                s.spans.iter().map(|s| s.text.as_str()).collect::<String>(),
                expected
            );
            let colors = if exit_code == 0 {
                (P.status_bg, P.status_fg)
            } else {
                (P.status_err_bg, P.status_err_fg)
            };
            assert_eq!((s.bg, s.fg), colors);
            assert_eq!(s.spans.contains(&Span::colored("#", P.root_fg)), is_root);
            assert_eq!(s.spans.contains(&Span::colored("⚙", P.jobs_fg)), jobs > 0);
        }
    }

    #[test]
    fn env_names_and_base_precedence() {
        for (conda, venv, show, expected) in [
            ("", "", true, None),
            ("base", "", true, Some("base")),
            ("/env/base", "", false, None),
            ("/env/base/", "/a/.venv/", true, Some(".venv")),
            ("base", "/project/venv", false, Some("venv")),
            ("", "custom", true, Some("custom")),
            ("/env/ml", "", false, Some("ml")),
            ("ml", "/a/.venv", true, Some("ml:.venv")),
        ] {
            let input = CollectInput {
                conda_default_env: Some(conda.into()),
                virtual_env: Some(venv.into()),
                show_conda_base: show,
                ..Default::default()
            };
            let segment = env::segment(&input, &P);
            assert_eq!(segment.as_ref().map(|s| s.spans[0].text.as_str()), expected);
        }
    }

    #[test]
    fn default_user_only_hides_local_non_root_context() {
        let mut input = CollectInput {
            user: "cat".into(),
            hostname: "mac.local".into(),
            ..Default::default()
        };
        for default in [None, Some(""), Some("other")] {
            input.default_user = default.map(Into::into);
            assert_eq!(
                context::segment(&input, &P).unwrap().spans,
                [Span::new("cat@mac")]
            );
        }
        input.default_user = Some("cat".into());
        assert!(context::segment(&input, &P).is_none());
        input.is_ssh = true;
        assert!(context::segment(&input, &P).is_some());
        input.is_ssh = false;
        input.is_root = true;
        let s = context::segment(&input, &P).unwrap();
        assert_eq!(
            s.spans,
            [Span::colored("cat", P.root_fg), Span::new("@mac")]
        );
        assert_eq!(s.fg, P.context_fg);
    }

    #[test]
    fn home_is_a_component_and_both_folds_preserve_cjk() {
        for (cwd, normal, short) in [
            ("/", "/", None),
            ("/cat", "~", None),
            ("/cats/x", "/cats/x", Some("…/x")),
            ("/cat/a", "~/a", None),
            ("/cat/a/b", "~/a/b", Some("…/b")),
            ("/cat/a/b/c", "~/a/b/c", Some("…/c")),
            ("/cat/a/b/项目/猫", "…/b/项目/猫", Some("…/猫")),
        ] {
            let input = CollectInput {
                cwd: cwd.into(),
                home_dir: Some("/cat".into()),
                ..Default::default()
            };
            let s = dir::segment(&input, &OPTS);
            assert_eq!(s.spans, [Span::new(normal)]);
            assert_eq!(s.short_spans.as_ref().map(|v| v[0].text.as_str()), short);
            let ascii = dir::segment(
                &input,
                &RenderOptions {
                    glyphs: &ASCII,
                    ..OPTS
                },
            );
            assert_eq!(ascii.spans[0].text, normal.replace('…', "..."));
        }
    }

    #[test]
    fn duration_boundaries_and_clock_override() {
        let mut input = CollectInput {
            clock: Some("01:23".into()),
            ..Default::default()
        };
        for (ms, expected) in [
            (1999, None),
            (2000, Some("2.0s")),
            (3400, Some("3.4s")),
            (59900, Some("59.9s")),
            (60000, Some("1m 00s")),
            (75000, Some("1m 15s")),
            (3599999, Some("59m 59s")),
            (3600000, Some("1h 00m 00s")),
            (3725000, Some("1h 02m 05s")),
        ] {
            input.duration_ms = Some(ms);
            let right = collect(&input, &OPTS).right;
            assert_eq!(right.clock.as_deref(), Some("01:23"));
            assert_eq!(right.duration.as_deref(), expected);
        }
        input.threshold_ms = u64::MAX;
        input.show_time = false;
        assert_eq!(collect(&input, &OPTS).right, RightPromptInfo::default());
        let live = local_clock().unwrap();
        assert_eq!(live.len(), 5);
        assert_eq!(&live[2..3], ":");
    }
}
