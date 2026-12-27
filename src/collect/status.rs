use super::CollectInput;
use crate::{
    config::RenderOptions,
    segment::{Segment, SegmentKind, Span},
};

pub(super) fn segment(input: &CollectInput, opts: &RenderOptions<'_>) -> Option<Segment> {
    let (p, g) = (opts.palette, opts.glyphs);
    let mut spans = Vec::new();
    let (bg, fg) = if input.exit_code != 0 {
        spans.push(Span::new(format!("{} {}", g.error, input.exit_code)));
        (p.status_err_bg, p.status_err_fg)
    } else {
        (p.status_bg, p.status_fg)
    };
    for (show, glyph, color) in [
        (input.is_root, g.root, p.root_fg),
        (input.jobs > 0, g.jobs, p.jobs_fg),
    ] {
        if show {
            if !spans.is_empty() {
                spans.push(Span::new(" "));
            }
            spans.push(Span::colored(glyph, color));
        }
    }
    (!spans.is_empty()).then(|| Segment::new(SegmentKind::Status, bg, fg, spans))
}
