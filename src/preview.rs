use std::{fmt::Write, path::Path};

use agnost::{
    config::{LayoutMode, RenderOptions, SeparatorStyle, ShellTarget, ThemeName},
    render::{RightPromptInfo, render},
    segment::{Segment, SegmentKind, Span},
    user_config::{Toolchain, UserConfig},
};
use clap::ValueEnum;

// Fixed plain IR: the gallery never consults the viewer's repository or clock.
fn examples(config: &UserConfig, opts: &RenderOptions<'_>, cols: usize) -> [String; 3] {
    let (p, g) = (opts.palette, opts.glyphs);
    let env = |name| Segment::new(SegmentKind::Env, p.env_bg, p.env_fg, vec![Span::new(name)]);
    let dir = |path: &str| config.dir.segment(Path::new(path), opts);
    let sample = |mut segments: Vec<Segment>, right: Option<&RightPromptInfo>, ok| {
        segments.retain(|s| config.segments.contains(&s.kind));
        segments.sort_by_key(|s| config.segments.iter().position(|k| *k == s.kind));
        render(&segments, right, ok, cols, opts)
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
        clock: config.show_time.then(|| "22:45".into()),
    };
    let mut daily = vec![dir("~/projects/agnost"), clean];
    if config.show_conda_base {
        daily.push(env("base"));
    }
    if config.toolchains.enabled
        && let Some(tool) = config.toolchains.detect.first()
    {
        let version = match tool {
            Toolchain::Rust => "1.99",
            Toolchain::Node => "22.11",
            Toolchain::Go => "1.24",
        };
        daily.push(Segment::new(
            SegmentKind::Toolchain,
            p.toolchain_bg,
            p.toolchain_fg,
            vec![Span::new(format!("{} {version}", tool.label()))],
        ));
    }
    let daily = sample(daily, Some(&right), true);
    right.duration = (config.threshold_ms <= 3400).then(|| "3.4s".into());
    let slow = sample(
        vec![env("torch"), dir("~/projects/ml/models/training"), dirty],
        Some(&right),
        true,
    );
    let ssh = sample(vec![error, remote, dir("/srv/app")], None, false);
    [daily, slow, ssh]
}

pub fn gallery(config: &UserConfig, cols: usize) -> String {
    let mut output = String::from("Themes · daily / dirty + slow / remote error\n");
    for &theme in ThemeName::value_variants() {
        let palette = config.palette.apply(theme);
        let opts = config.options(&palette, ShellTarget::Raw);
        writeln!(output, "\n{theme}").unwrap();
        for line in examples(config, &opts, cols) {
            writeln!(output, "{line}").unwrap();
        }
    }
    writeln!(output, "\nSeparators · {}", config.theme).unwrap();
    let palette = config.palette.apply(config.theme);
    for (label, style) in [
        ("sharp", SeparatorStyle::Sharp),
        ("round", SeparatorStyle::Round),
        ("ascii", SeparatorStyle::Ascii),
    ] {
        let mut opts = config.options(&palette, ShellTarget::Raw);
        opts.layout = LayoutMode::SingleLine;
        opts.glyphs = style.resolve().glyphs();
        let [daily, ..] = examples(config, &opts, cols.saturating_sub(7));
        writeln!(output, "{label:7}{daily}").unwrap();
    }
    output
}
