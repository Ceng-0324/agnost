use super::CollectInput;
use crate::{
    config::RenderOptions,
    segment::{Segment, SegmentKind, Span},
};
use std::path::{Path, PathBuf};

pub(super) fn segment(input: &CollectInput, opts: &RenderOptions<'_>) -> Segment {
    let suffix = input
        .home_dir
        .as_deref()
        .filter(|home| !home.as_os_str().is_empty())
        .and_then(|home| input.cwd.strip_prefix(home).ok());
    let path = match suffix {
        Some(rest) if rest.as_os_str().is_empty() => PathBuf::from("~"),
        Some(rest) => Path::new("~").join(rest),
        None => input.cwd.clone(),
    };
    let depth = path.components().count();
    let tail = |keep| {
        let last = path.components().skip(depth - keep).collect::<PathBuf>();
        format!("{}/{}", opts.glyphs.ellipsis, last.display())
    };
    let text = if depth > 4 {
        tail(3)
    } else {
        path.display().to_string()
    };
    let p = opts.palette;
    let mut dir = Segment::new(SegmentKind::Dir, p.dir_bg, p.dir_fg, vec![Span::new(text)]);
    if depth > 2 {
        dir.short_spans = Some(vec![Span::new(tail(1))]);
    }
    dir
}
