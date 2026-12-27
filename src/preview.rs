use std::fmt::Write;

use agnost::{
    config::{LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
    render::{RightPromptInfo, render},
    segment::{Segment, SegmentKind, Span},
};
use clap::ValueEnum;

use crate::Terminal;

// Fixed plain IR: the gallery never consults the viewer's repository or clock.
fn examples(opts: &RenderOptions<'_>, cols: usize) -> [String; 3] {
    let (p, g) = (opts.palette, opts.glyphs);
    let env = |name| Segment::new(SegmentKind::Env, p.env_bg, p.env_fg, vec![Span::new(name)]);
    let dir = |path: String| {
        let mut s = Segment::new(SegmentKind::Dir, p.dir_bg, p.dir_fg, vec![Span::new(&path)]);
        let last = path.rsplit('/').next().unwrap();
        s.short_spans = Some(vec![Span::new(format!("{}/{last}", g.ellipsis))]);
        s
    };
    let clean = Segment::new(
        SegmentKind::Git,
        p.git_clean_bg,
        p.git_clean_fg,
        vec![Span::new(format!("{} main", g.branch))],
    );
    let dirty = Segment::new(
        SegmentKind::Git,
        p.git_dirty_bg,
        p.git_dirty_fg,
        vec![Span::new(format!(
            "{} feat/async {}{}",
            g.branch, g.ahead, g.dirty
        ))],
    );
    let error = Segment::new(
        SegmentKind::Status,
        p.status_err_bg,
        p.status_err_fg,
        vec![Span::new(format!("{} 127", g.error))],
    );
    let remote = Segment::new(
        SegmentKind::Context,
        p.context_bg,
        p.context_fg,
        vec![Span::new("jaxson@prod")],
    );
    let mut right = RightPromptInfo {
        duration: None,
        clock: Some("22:45".into()),
    };
    let daily = render(
        &[env("base"), dir("~/projects/agnost".into()), clean],
        Some(&right),
        true,
        cols,
        opts,
    );
    right.duration = Some("3.4s".into());
    let slow = render(
        &[
            env("torch"),
            dir(format!("{}/ml/models/training", g.ellipsis)),
            dirty,
        ],
        Some(&right),
        true,
        cols,
        opts,
    );
    let ssh = render(
        &[error, remote, dir("/srv/app".into())],
        None,
        false,
        cols,
        opts,
    );
    [daily, slow, ssh]
}

pub fn gallery(terminal: Terminal, cols: usize) -> String {
    let mut output = String::from("Themes · daily / dirty + slow / remote error\n");
    for &theme in ThemeName::value_variants() {
        let opts = terminal.options(theme, ShellTarget::Raw);
        writeln!(output, "\n{theme}").unwrap();
        for line in examples(&opts, cols) {
            writeln!(output, "{line}").unwrap();
        }
    }
    output.push_str("\nSeparators · polish-dark\n");
    for (label, style) in [
        ("sharp", SeparatorStyle::Sharp),
        ("round", SeparatorStyle::Round),
        ("ascii", SeparatorStyle::Ascii),
    ] {
        let mut opts = terminal.options(ThemeName::default(), ShellTarget::Raw);
        opts.layout = LayoutMode::SingleLine;
        opts.glyphs = style.resolve().glyphs();
        let [daily, ..] = examples(&opts, cols.saturating_sub(7));
        writeln!(output, "{label:7}{daily}").unwrap();
    }
    output
}
