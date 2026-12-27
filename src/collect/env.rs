use super::CollectInput;
use crate::{
    segment::{Segment, SegmentKind, Span},
    theme::Palette,
};
use std::path::Path;

fn basename(path: Option<&str>) -> Option<&str> {
    Path::new(path?).file_name()?.to_str()
}

pub(super) fn segment(input: &CollectInput, p: &Palette) -> Option<Segment> {
    let conda = basename(input.conda_default_env.as_deref())
        .filter(|&name| name != "base" || input.show_conda_base);
    let name = match (conda, basename(input.virtual_env.as_deref())) {
        (None, None) => return None,
        (Some(name), None) | (None | Some("base"), Some(name)) => name.to_owned(),
        (Some(conda), Some(venv)) => format!("{conda}:{venv}"),
    };
    Some(Segment::new(
        SegmentKind::Env,
        p.env_bg,
        p.env_fg,
        vec![Span::new(name)],
    ))
}
