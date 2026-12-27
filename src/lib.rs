//! Live prompt collection and pure rendering. Resolve terminal capabilities once.
//!
//! ```
//! use agnost::{
//!     collect::{CollectInput, collect},
//!     config::{ColorMode, LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
//!     render::render,
//! };
//!
//! let palette = ThemeName::default().palette();
//! let opts = RenderOptions {
//!     palette,
//!     glyphs: SeparatorStyle::Auto.resolve().glyphs(),
//!     color_mode: ColorMode::Auto.resolve(),
//!     shell: ShellTarget::Raw,
//!     layout: LayoutMode::TwoLine,
//! };
//! let mut input = CollectInput::from_process()?;
//! input.duration_ms = Some(3400);
//! let state = collect(&input, &opts);
//! let prompt = render(&state.segments, Some(&state.right), state.last_exit_ok, 80, &opts);
//! assert!(!prompt.is_empty());
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! Collectors supply plain spans (including optional compact forms), never ANSI
//! or pre-escaped shell strings. For Zsh with `PROMPT_SUBST`, expand the result
//! through a fixed parameter reference rather than using it as shell source.

#[cfg(unix)]
pub mod cache;
#[cfg(unix)]
pub mod collect;
pub mod config;
pub mod render;
pub mod segment;
pub mod style;
pub mod theme;
#[cfg(unix)]
pub mod user_config;
