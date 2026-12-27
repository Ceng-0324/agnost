//! Pure prompt rendering. Resolve terminal capabilities before entering the renderer.
//!
//! ```
//! use agnost::{
//!     config::{ColorMode, LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
//!     render::render,
//!     segment::{Segment, SegmentKind, Span},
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
//! let dir = Segment::new(SegmentKind::Dir, palette.dir_bg, palette.dir_fg,
//!                        vec![Span::new("~/src")]);
//! let prompt = render(&[dir], None, true, 80, &opts);
//! assert!(prompt.contains("~/src"));
//! ```
//!
//! Collectors supply plain spans (including optional compact forms), never ANSI
//! or pre-escaped shell strings. For Zsh with `PROMPT_SUBST`, expand the result
//! through a fixed parameter reference rather than using it as shell source.

pub mod config;
pub mod render;
pub mod segment;
pub mod style;
pub mod theme;
