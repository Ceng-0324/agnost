#![cfg(unix)]

use std::{path::Path, time::Duration};

use agnost::{
    collect::{CollectInput, collect},
    config::{LayoutMode, ShellTarget, ThemeName},
    segment::{Priority, Segment, SegmentKind},
    style::Color,
    user_config::{Toolchain, UserConfig},
};
use clap::ValueEnum;

fn parse(text: &str) -> UserConfig {
    UserConfig::parse(Path::new("settings.toml"), text).unwrap()
}

#[test]
fn all_theme_names_and_aliases_serialize_canonically() {
    for &theme in ThemeName::value_variants() {
        let c = parse(&format!("theme = '{theme}'"));
        assert_eq!(c.theme, theme);
        assert_eq!(parse(&c.to_toml()), c);
    }
    for (alias, name) in [
        ("catppuccin-mocha", "catppuccin"),
        ("solarized-dark", "solarized"),
        ("gruvbox-dark", "gruvbox"),
    ] {
        let c = parse(&format!("theme = '{alias}'"));
        assert_eq!(c.theme.to_string(), name);
        assert!(c.to_toml().contains(&format!("theme = \"{name}\"")));
    }
}

#[test]
fn typed_configuration_round_trips_and_supplies_collector_inputs() {
    let text = r##"# CRLF, mixed quotes, and comments between tokens
    theme = 'nord'
    layout = "single-line"
    sync = true
    transient = true
    show_conda_base = false
    show_time = false
    threshold_ms = 18446744073709551615
    git_timeout_ms = 0
    segments = [ # ] not the end
        'git', "toolchain", # comment with a quote '

        'dir', 'git',
    ] # last comma is optional
    [ toolchains ]
    enabled = true
    detect = ["go", # comment
        'rust', 'go']
    timeout_ms = 72
    [palette] # test # inside quotes
    dir_bg = "#005F87"# do not drop the value
    toolchain_fg = '#eEeEeE'
    "##;
    let config = parse(&text.replace('\n', "\r\n"));
    assert_eq!(config, parse(&config.to_toml()));
    assert_eq!(config.theme, ThemeName::Nord);
    assert_eq!(config.layout, LayoutMode::SingleLine);
    assert!(config.sync && config.transient);
    let p = config.palette.apply(config.theme);
    assert_eq!(p.dir_bg, Color::hex(0x005f87, 24));
    assert_eq!(p.toolchain_fg, Color::hex(0xeeeeee, 255));
    assert_eq!(p.env_bg, ThemeName::Nord.palette().env_bg);
    let input = CollectInput::with_config(config);
    assert_eq!(
        input.segments,
        [SegmentKind::Git, SegmentKind::Toolchain, SegmentKind::Dir]
    );
    assert!(!input.show_time && !input.show_conda_base);
    assert_eq!(input.git_timeout, Duration::ZERO);
    assert_eq!(input.threshold_ms, u64::MAX);
    assert!(input.toolchains.enabled);
    assert_eq!(input.toolchains.timeout_ms, 72);
    assert_eq!(input.toolchains.detect, [Toolchain::Go, Toolchain::Rust]);
}

#[test]
fn all_slots_and_segment_names_are_available() {
    let slots = "frame_fg prompt_ok_fg prompt_err_fg status_err_bg status_err_fg status_bg status_fg root_fg jobs_fg env_bg env_fg toolchain_bg toolchain_fg context_bg context_fg dir_bg dir_fg git_clean_bg git_clean_fg git_dirty_bg git_dirty_fg duration_fg clock_fg";
    let mut text = String::from("[palette]\n");
    for slot in slots.split_whitespace() {
        text.push_str(&format!("{slot} = '#123abc'\n"));
    }
    let config = parse(&text);
    assert_eq!(config.palette.iter().count(), 23);
    for (_, color) in config.palette.iter() {
        assert_eq!(color.rgb, (18, 58, 188));
    }
    for &theme in ThemeName::value_variants() {
        let p = theme.palette();
        assert_ne!(p.toolchain_bg, p.env_bg);
        assert_ne!(p.toolchain_bg, p.dir_bg);
        let s = Segment::new(
            SegmentKind::Toolchain,
            p.toolchain_bg,
            p.toolchain_fg,
            vec![],
        );
        assert_eq!(s.priority, Priority::Low);
    }
    for &kind in SegmentKind::value_variants() {
        assert_eq!(kind.to_string().parse::<SegmentKind>().unwrap(), kind);
    }
}

#[test]
fn parser_rejects_bad_tokens_and_reports_the_offending_line() {
    for (text, line, reason) in [
        ("\nno_such_key = true", 2, "unknown"),
        ("[dir]\nshow_time=true", 2, "unknown"),
        ("[palette]\nfoo='#000000'", 2, "unknown"),
        ("# hello\n[tools]", 2, "unknown"),
        ("[dir", 1, "expected"),
        ("[dir]\n[dir]", 2, "duplicate"),
        ("theme='nord'\ntheme='nord'", 2, "duplicate"),
        ("theme='nord' junk", 1, "trailing"),
        ("theme='nord", 1, "unterminated"),
        ("theme=\"nord\\\"", 1, "escape"),
        ("separator='bad'", 1, "bad"),
        ("color_mode=ansi256", 1, "quoted"),
        ("layout='single'", 1, "layout"),
        ("show_time = 'true'", 1, "true or false"),
        ("sync = 1", 1, "true or false"),
        ("transient true", 1, "="),
        ("threshold_ms=-1", 1, "integer"),
        ("threshold_ms=01", 1, "integer"),
        ("threshold_ms=18446744073709551616", 1, "integer"),
        ("[dir]\ncompact_to=0", 2, "positive"),
        ("segments='git'", 1, "array"),
        ("segments=['git'\n 'dir']", 2, "expected"),
        ("segments=['git',,]", 1, "quoted"),
        ("segments=[\n # ok\n 'bogus']", 3, "bogus"),
        ("segments=[\n'git',", 2, "unterminated"),
        ("segments=[]]", 1, "trailing"),
        ("[toolchains]\ndetect=[\n'python']", 3, "python"),
        ("[palette]\ndir_bg='#fff'", 2, "RRGGBB"),
        ("[palette]\ndir_bg='#fg0022'", 2, "RRGGBB"),
        ("[palette]\ndir_bg='#猫猫'", 2, "RRGGBB"),
        ("[palette]\ndir_bg=\"#005f87\"\0", 2, "control"),
    ] {
        let error = UserConfig::parse(Path::new("bad.toml"), text)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(&format!("bad.toml:{line}: ")) && error.contains(reason),
            "{text:?} -> {error}"
        );
    }
}

#[test]
fn nearest_color_matches_cube_and_grayscale_including_ties() {
    for (hex, index) in [
        ("#000000", 16),
        ("#ffffff", 231),
        ("#FF0000", 196),
        ("#00ff00", 46),
        ("#0000FF", 21),
        ("#005f87", 24),
        ("#015E88", 24),
        ("#585858", 240),
        ("#080808", 232),
        ("#808080", 244),
        ("#eeeeee", 255),
        ("#0d0d0d", 232),
        ("#7373ff", 63),
    ] {
        assert_eq!(Color::from_hex(hex).unwrap().ansi256, index, "{hex}");
    }
}

#[test]
fn custom_dir_folds_respect_home_components_and_never_expand() {
    let config = parse(
        "separator='sharp'\nsegments=['dir']\n[dir]\nmax_depth=5\ntruncate_to=3\ncompact_to=2",
    );
    let opts = config.options(config.theme.palette(), ShellTarget::Raw);
    let mut input = CollectInput {
        cwd: "/home/cat/a/b/c/猫".into(),
        home_dir: Some("/home/cat".into()),
        ..CollectInput::with_config(config)
    };
    let dir = |input: &CollectInput| collect(input, &opts).segments.pop().unwrap();
    assert_eq!(dir(&input).spans[0].text, "~/a/b/c/猫");
    input.cwd.push("项目");
    let s = dir(&input);
    assert_eq!(s.spans[0].text, "…/c/猫/项目");
    assert_eq!(s.short_spans.unwrap()[0].text, "…/猫/项目");
    input.dir.compact_to = usize::MAX;
    assert!(dir(&input).short_spans.is_none());
    input.dir.truncate_to = usize::MAX;
    assert_eq!(dir(&input).spans[0].text, "~/a/b/c/猫/项目");
}
