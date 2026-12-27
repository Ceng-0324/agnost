mod completions;
mod doctor;
mod preview;
mod shell;

use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use agnost::{
    collect::{CollectInput, CollectMode, collect},
    config::{ColorMode, LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
    render::{render, render_transient},
    user_config::UserConfig,
};
use clap::{Args, Parser, Subcommand, ValueHint};
use completions::CompletionShell;

#[derive(Parser)]
#[command(version, about = "agnost segmented prompt engine")]
struct Cli {
    /// Use this config file instead of AGNOST_CONFIG or the XDG default.
    #[arg(long, global = true, value_name = "PATH", value_hint = ValueHint::FilePath)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a live prompt without a final newline.
    Render(Render),
    /// Print shell integration code.
    Init {
        #[command(subcommand)]
        shell: Shell,
    },
    /// Generate shell completions without loading user configuration.
    Completions {
        #[arg(value_enum)]
        shell: CompletionShell,
    },
    /// Compare themes and separator skins, or edit settings in a live studio.
    Preview {
        #[command(flatten)]
        prompt: Prompt,
        /// Open the interactive theme studio (requires a TTY).
        #[arg(short, long)]
        interactive: bool,
        /// Force width (studio: live terminal size; otherwise COLUMNS or 92).
        #[arg(long)]
        cols: Option<usize>,
    },
    /// Inspect terminal, shell and Git settings and time the live pipeline.
    Doctor,
    /// Generate or validate the optional config file.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print a commented template, ignoring existing files and the environment.
    Default,
    /// Check the active file and print effective settings.
    Check,
}

#[derive(Subcommand)]
enum Shell {
    /// Install hooks with eval "$(agnost init zsh)" in .zshrc.
    Zsh {
        #[command(flatten)]
        options: InitOptions,
        /// Wait for one Full render instead of refreshing asynchronously in ZLE.
        #[arg(long, conflicts_with = "fast")]
        sync: bool,
    },
    /// Install hooks with eval "$(agnost init bash)" in .bashrc.
    Bash(InitOptions),
    /// Install hooks with agnost init fish | source in config.fish.
    Fish(InitOptions),
}

#[derive(Args)]
struct InitOptions {
    #[command(flatten)]
    prompt: Prompt,
    /// Use metadata and snapshots only; never run Git or version probes.
    #[arg(long)]
    fast: bool,
}

#[derive(Args)]
struct Prompt {
    /// Show installed project toolchain versions.
    #[arg(long, conflicts_with = "no_toolchains")]
    toolchains: bool,
    /// Disable project toolchain detection.
    #[arg(long)]
    no_toolchains: bool,
    #[arg(long, value_enum)]
    separator: Option<SeparatorStyle>,
    #[arg(long, value_enum)]
    color_mode: Option<ColorMode>,
    #[arg(long, value_enum)]
    theme: Option<ThemeName>,
    /// Put input on the segment line and omit the right column.
    #[arg(long)]
    single_line: bool,
    /// Fold submitted lines in ZLE (render: emit only the chevron).
    #[arg(long)]
    transient: bool,
    /// Hide Conda's base environment.
    #[arg(long)]
    no_conda_base: bool,
    /// Hide the clock, retaining slow command durations.
    #[arg(long)]
    no_time: bool,
    /// Minimum duration to show, in milliseconds.
    #[arg(long)]
    threshold_ms: Option<u64>,
    /// Shared Git subprocess budget, in milliseconds.
    #[arg(long)]
    git_timeout_ms: Option<u64>,
}

impl Prompt {
    fn apply(&self, config: &mut UserConfig) {
        if self.toolchains || self.no_toolchains {
            config.toolchains.enabled = self.toolchains;
        }
        config.separator = self.separator.unwrap_or(config.separator);
        config.color_mode = self.color_mode.unwrap_or(config.color_mode);
        config.theme = self.theme.unwrap_or(config.theme);
        if self.single_line {
            config.layout = LayoutMode::SingleLine;
        }
        config.transient |= self.transient;
        config.show_conda_base &= !self.no_conda_base;
        config.show_time &= !self.no_time;
        config.threshold_ms = self.threshold_ms.unwrap_or(config.threshold_ms);
        config.git_timeout_ms = self.git_timeout_ms.unwrap_or(config.git_timeout_ms);
    }
}

#[derive(Args)]
struct Render {
    #[command(flatten)]
    prompt: Prompt,
    /// Use metadata and snapshots only; never run Git or version probes.
    #[arg(long)]
    fast: bool,
    #[arg(long, value_enum, default_value_t = ShellTarget::Zsh)]
    shell: ShellTarget,
    /// Prefix one line: 1 if a Full pass is needed, otherwise 0.
    #[arg(long)]
    with_refresh_hint: bool,
    /// Internal hook format: optional history prefix, newline, full prompt.
    #[arg(long, hide = true)]
    zsh_frame: bool,
    #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
    exit_code: i32,
    #[arg(long, default_value_t = 0)]
    jobs: usize,
    #[arg(long)]
    duration_ms: Option<u64>,
    /// Terminal width (defaults to COLUMNS or 80).
    #[arg(long)]
    cols: Option<usize>,
}

fn columns(cols: Option<usize>, fallback: usize) -> usize {
    // Untrusted COLUMNS must not turn right alignment into an enormous allocation.
    cols.or_else(|| env::var("COLUMNS").ok()?.parse().ok())
        .unwrap_or(fallback)
        .min(u16::MAX as usize)
}

fn live(input: &CollectInput, opts: &RenderOptions<'_>, cols: usize) -> (String, bool) {
    let state = collect(input, opts);
    let prompt = render(
        &state.segments,
        Some(&state.right),
        state.last_exit_ok,
        cols,
        opts,
    );
    (prompt, state.needs_refresh)
}

impl Render {
    fn run(self, mut config: UserConfig) -> io::Result<String> {
        self.prompt.apply(&mut config);
        let palette = config.palette.apply(config.theme);
        let opts = config.options(&palette, self.shell);
        let mut frame = String::new();
        // The file setting controls ZLE history, not standalone prompt rendering.
        if self.prompt.transient && !self.zsh_frame {
            if self.with_refresh_hint {
                frame.push_str("0\n");
            }
            frame.push_str(&render_transient(self.exit_code == 0, &opts));
            return Ok(frame);
        }
        let transient = config.transient;
        let input = CollectInput {
            mode: if self.fast {
                CollectMode::Fast
            } else {
                CollectMode::Full
            },
            exit_code: self.exit_code,
            jobs: self.jobs,
            duration_ms: self.duration_ms,
            ..CollectInput::from_process_with(config)?
        };
        let (prompt, pending) = live(&input, &opts, columns(self.cols, 80));
        if !self.with_refresh_hint && !self.zsh_frame {
            return Ok(prompt);
        }
        if self.with_refresh_hint {
            frame.push_str(if pending { "1\n" } else { "0\n" });
        }
        if self.zsh_frame {
            // This prefix only contains trusted glyphs and SGR, never a newline.
            if transient {
                frame.push_str(&render_transient(self.exit_code == 0, &opts));
            }
            frame.push('\n');
        }
        frame.push_str(&prompt);
        Ok(frame)
    }
}

fn run(cli: Cli) -> io::Result<String> {
    let load = || -> io::Result<UserConfig> {
        let mut config = UserConfig::load(cli.config.as_deref())
            .map_err(|e| io::Error::new(e.kind(), format!("Config: {e}")))?;
        config.apply_env();
        Ok(config)
    };
    match cli.command {
        Command::Completions { shell } => Ok(completions::generate(shell)),
        Command::Render(args) => args.run(load()?),
        Command::Init { shell } => shell::init(shell, cli.config.as_deref(), load()?.sync),
        Command::Preview {
            prompt,
            cols,
            interactive: true,
        } => preview::interactive(&prompt, cols, cli.config.as_deref()),
        Command::Preview { prompt, cols, .. } => {
            let mut config = load()?;
            prompt.apply(&mut config);
            Ok(preview::gallery(&config, columns(cols, 92)))
        }
        Command::Doctor => doctor::report(load()?),
        Command::Config {
            action: ConfigAction::Default,
        } => Ok(UserConfig::default().to_toml()),
        Command::Config {
            action: ConfigAction::Check,
        } => {
            let config = load()?;
            Ok(format!("Config: {}\n{}", config.source(), config.to_toml()))
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()).and_then(|output| io::stdout().lock().write_all(output.as_bytes())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("agnost: {}", err.to_string().replace(char::is_control, "?"));
            ExitCode::FAILURE
        }
    }
}

const CLT_GIT: &str = "/Library/Developer/CommandLineTools/usr/bin/git";
const XCODE_GIT: &str = "/Applications/Xcode.app/Contents/Developer/usr/bin/git";
