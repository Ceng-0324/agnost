mod doctor;
mod preview;
mod shell;

use std::{
    env,
    io::{self, Write},
    time::Duration,
};

use agnost::{
    collect::{CollectInput, collect},
    config::{ColorMode, LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
    render::{render, render_transient},
};
use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "agnost segmented prompt engine")]
struct Cli {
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
    /// Compare all themes and separator skins.
    Preview {
        #[command(flatten)]
        terminal: Terminal,
        /// Terminal width (defaults to COLUMNS or 92).
        #[arg(long)]
        cols: Option<usize>,
    },
    /// Inspect terminal, shell and Git settings and time the live pipeline.
    Doctor,
}

#[derive(Subcommand)]
enum Shell {
    /// Install hooks with eval "$(agnost init zsh)" in .zshrc.
    Zsh(Prompt),
}

#[derive(Args, Default)]
struct Terminal {
    #[arg(long, value_enum, default_value_t)]
    separator: SeparatorStyle,
    #[arg(long, value_enum, default_value_t)]
    color_mode: ColorMode,
}

impl Terminal {
    fn options(&self, theme: ThemeName, shell: ShellTarget) -> RenderOptions<'static> {
        RenderOptions {
            palette: theme.palette(),
            glyphs: self.separator.resolve().glyphs(),
            color_mode: self.color_mode.resolve(),
            layout: LayoutMode::TwoLine,
            shell,
        }
    }
}

#[derive(Args)]
struct Prompt {
    #[command(flatten)]
    terminal: Terminal,
    #[arg(long, value_enum, default_value_t = default_theme())]
    theme: ThemeName,
    /// Put input on the segment line and omit the right column.
    #[arg(long)]
    single_line: bool,
    /// Use a chevron only (with init: fold submitted lines in ZLE).
    #[arg(long)]
    transient: bool,
    /// Hide Conda's base environment.
    #[arg(long)]
    no_conda_base: bool,
    /// Hide the clock, retaining slow command durations.
    #[arg(long)]
    no_time: bool,
    /// Minimum duration to show, in milliseconds.
    #[arg(long, default_value_t = 2000)]
    threshold_ms: u64,
    /// Shared Git subprocess budget, in milliseconds.
    #[arg(long, default_value_t = 150)]
    git_timeout_ms: u64,
}

impl Prompt {
    fn options(&self, shell: ShellTarget) -> RenderOptions<'static> {
        let mut opts = self.terminal.options(self.theme, shell);
        if self.single_line {
            opts.layout = LayoutMode::SingleLine;
        }
        opts
    }
}

#[derive(Args)]
struct Render {
    #[command(flatten)]
    prompt: Prompt,
    #[arg(long, value_enum, default_value_t = ShellTarget::Zsh)]
    shell: ShellTarget,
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

fn default_theme() -> ThemeName {
    env::var("AGNOST_THEME")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_default()
}

fn columns(cols: Option<usize>, fallback: usize) -> usize {
    // Untrusted COLUMNS must not turn right alignment into an enormous allocation.
    cols.or_else(|| env::var("COLUMNS").ok()?.parse().ok())
        .unwrap_or(fallback)
        .min(u16::MAX as usize)
}

fn live(input: &CollectInput, opts: &RenderOptions<'_>, cols: usize) -> String {
    let state = collect(input, opts);
    render(
        &state.segments,
        Some(&state.right),
        state.last_exit_ok,
        cols,
        opts,
    )
}

impl Render {
    fn run(self) -> io::Result<String> {
        let opts = self.prompt.options(self.shell);
        if self.prompt.transient {
            return Ok(render_transient(self.exit_code == 0, &opts));
        }
        let input = CollectInput {
            exit_code: self.exit_code,
            jobs: self.jobs,
            duration_ms: self.duration_ms,
            show_conda_base: !self.prompt.no_conda_base,
            show_time: !self.prompt.no_time,
            threshold_ms: self.prompt.threshold_ms,
            git_timeout: Duration::from_millis(self.prompt.git_timeout_ms),
            ..CollectInput::from_process()?
        };
        Ok(live(&input, &opts, columns(self.cols, 80)))
    }
}

fn main() -> io::Result<()> {
    let output = match Cli::parse().command {
        Command::Render(args) => args.run()?,
        Command::Init {
            shell: Shell::Zsh(prompt),
        } => shell::zsh::init(&prompt)?,
        Command::Preview { terminal, cols } => preview::gallery(terminal, columns(cols, 92)),
        Command::Doctor => doctor::report()?,
    };
    io::stdout().lock().write_all(output.as_bytes())
}

const CLT_GIT: &str = "/Library/Developer/CommandLineTools/usr/bin/git";
const XCODE_GIT: &str = "/Applications/Xcode.app/Contents/Developer/usr/bin/git";
