//! Layout is decided on borrowed, plain text before emitting any terminal escapes.
use unicode_width::UnicodeWidthStr;

use crate::{
    config::{LayoutMode, RenderOptions},
    segment::{Segment, Span},
    style::{Color, Writer, plain},
    theme::GlyphSet,
};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RightPromptInfo {
    pub duration: Option<String>,
    pub clock: Option<String>,
}

#[derive(Default, Clone, Copy)]
struct Right<'a> {
    duration: Option<&'a str>,
    clock: Option<&'a str>,
}

impl<'a> Right<'a> {
    fn new(info: Option<&'a RightPromptInfo>) -> Self {
        Self {
            duration: info
                .and_then(|i| i.duration.as_deref())
                .filter(|s| !s.is_empty()),
            clock: info
                .and_then(|i| i.clock.as_deref())
                .filter(|s| !s.is_empty()),
        }
    }

    fn width(self, glyphs: &GlyphSet) -> usize {
        let divider = if self.duration.is_some() && self.clock.is_some() {
            2 + glyphs.divider.width()
        } else {
            0
        };
        self.duration.map_or(0, width) + divider + self.clock.map_or(0, width)
    }

    fn write(self, out: &mut Writer, opts: &RenderOptions<'_>) {
        if let Some(duration) = self.duration {
            out.fg(opts.palette.duration_fg);
            out.text(duration);
        }
        if let Some(clock) = self.clock {
            out.fg(opts.palette.clock_fg);
            if self.duration.is_some() {
                out.spaces(1);
                out.text(opts.glyphs.divider);
                out.spaces(1);
            }
            out.text(clock);
        }
        out.reset();
    }
}

fn width(text: &str) -> usize {
    plain(text).width()
}

struct Block<'a> {
    segment: &'a Segment,
    spans: &'a [Span],
    width: usize,
}

impl<'a> Block<'a> {
    fn new(segment: &'a Segment, spans: &'a [Span]) -> Option<Self> {
        if spans.iter().all(|span| span.text.is_empty()) {
            return None;
        }
        // Style boundaries need not be Unicode boundaries (e.g. a variation
        // selector in a separate span). Measure the entire visible run.
        let text_width = match spans {
            [span] => width(&span.text),
            _ => width(&spans.iter().map(|s| s.text.as_str()).collect::<String>()),
        };
        Some(Self {
            segment,
            spans,
            width: text_width + 2,
        })
    }
}

fn transition(prev: Color, next: Color, opts: &RenderOptions<'_>) -> &'static str {
    if prev.matches(next, opts.color_mode) {
        opts.glyphs.same_bg
    } else {
        opts.glyphs.diff_bg
    }
}

fn chain_width(blocks: &[Block<'_>], opts: &RenderOptions<'_>) -> usize {
    if blocks.is_empty() {
        return 0;
    }
    let separators = blocks
        .windows(2)
        .map(|pair| transition(pair[0].segment.bg, pair[1].segment.bg, opts).width());
    opts.glyphs.open.width()
        + opts.glyphs.close.width()
        + separators.sum::<usize>()
        + blocks.iter().map(|block| block.width).sum::<usize>()
}

fn write_chain(out: &mut Writer, blocks: &[Block<'_>], opts: &RenderOptions<'_>) {
    let g = opts.glyphs;
    let mut previous: Option<Color> = None;
    for block in blocks {
        let Segment { bg, fg, .. } = *block.segment;
        if let Some(prev) = previous {
            if prev.matches(bg, opts.color_mode) {
                out.fg(fg);
            } else {
                out.bg(bg);
                out.fg(prev);
            }
            out.text(transition(prev, bg, opts));
        } else {
            if !g.open.is_empty() {
                out.fg(bg);
                out.text(g.open);
            }
            out.bg(bg);
        }
        out.spaces(1);
        let mut current = None;
        for span in block.spans {
            let color = span.fg.unwrap_or(fg);
            if current != Some(color) {
                out.fg(color);
                current = Some(color);
            }
            out.text(&span.text);
        }
        out.spaces(1);
        previous = Some(bg);
    }
    if let Some(last) = previous {
        out.reset();
        out.fg(last);
        out.text(g.close);
        out.reset();
    }
}

fn write_prompt(out: &mut Writer, last_exit_ok: bool, opts: &RenderOptions<'_>) {
    out.fg(if last_exit_ok {
        opts.palette.prompt_ok_fg
    } else {
        opts.palette.prompt_err_fg
    });
    out.text(opts.glyphs.prompt);
    out.reset();
    out.spaces(1);
}

/// Render without collecting state or consulting the environment. Single-line mode
/// reserves the end of the chain for input instead of padding out a right column.
pub fn render(
    segments: &[Segment],
    right: Option<&RightPromptInfo>,
    last_exit_ok: bool,
    columns: usize,
    opts: &RenderOptions<'_>,
) -> String {
    let g = opts.glyphs;
    let two_line = opts.layout == LayoutMode::TwoLine;
    let available = columns.saturating_sub(1);
    let frame = if two_line && g.top.width() <= available {
        g.top
    } else {
        ""
    };
    // Single-line: reserve a gap, the chevron, and a trailing space.
    let reserved = if two_line {
        frame.width()
    } else {
        g.prompt.width() + 2
    };
    let budget = available.saturating_sub(reserved);
    let mut right = Right::new(if two_line { right } else { None });
    let mut blocks: Vec<_> = segments
        .iter()
        .filter_map(|s| Block::new(s, &s.spans))
        .collect();
    let mut left = chain_width(&blocks, opts);
    let mut rhs = right.width(g);
    // Preserve the prototype's two-cell minimum gap between the two sides.
    let fits = |left: usize, rhs: usize| left + rhs + if rhs > 0 { 2 } else { 0 } <= budget;
    if !fits(left, rhs) {
        blocks.retain_mut(|block| {
            if let Some(short) = &block.segment.short_spans {
                let Some(compact) = Block::new(block.segment, short) else {
                    return false;
                };
                *block = compact;
            }
            true
        });
        left = chain_width(&blocks, opts);
    }
    if !fits(left, rhs) {
        right.clock = None;
        rhs = right.width(g);
    }
    if !fits(left, rhs) {
        rhs = 0;
    }
    // Even a compact directory can contain an arbitrarily long component.
    if left > budget {
        // Don't sacrifice other blocks for one that cannot fit even by itself.
        blocks.retain(|block| block.width + g.open.width() + g.close.width() <= budget);
        left = chain_width(&blocks, opts);
    }
    while left > budget {
        let (index, _) = blocks
            .iter()
            .enumerate()
            .min_by_key(|(_, b)| b.segment.priority)
            .unwrap();
        blocks.remove(index);
        left = chain_width(&blocks, opts);
    }

    let mut out = Writer::new(opts.color_mode, opts.shell);
    if !frame.is_empty() {
        out.fg(opts.palette.frame_fg);
        out.text(frame);
        out.reset();
    }
    write_chain(&mut out, &blocks, opts);
    if two_line {
        if rhs > 0 {
            out.spaces(budget - left - rhs);
            right.write(&mut out, opts);
        }
        out.newline();
        out.fg(opts.palette.frame_fg);
        out.text(g.bottom);
    } else if !blocks.is_empty() {
        out.spaces(1);
    }
    write_prompt(&mut out, last_exit_ok, opts);
    out.finish()
}

/// A command-history prefix with no frame, segment chain, or right column.
pub fn render_transient(last_exit_ok: bool, opts: &RenderOptions<'_>) -> String {
    let mut out = Writer::new(opts.color_mode, opts.shell);
    write_prompt(&mut out, last_exit_ok, opts);
    out.finish()
}
