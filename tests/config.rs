use agnost::{
    config::{
        ColorMode, LayoutMode, ResolvedColorMode, ResolvedSeparator, SeparatorStyle, ThemeName,
    },
    style::Color,
};
use clap::ValueEnum;

#[test]
fn cli_names_round_trip_to_the_expected_palettes() {
    assert_eq!(ThemeName::default(), ThemeName::PolishDark);
    assert_eq!(LayoutMode::default(), LayoutMode::TwoLine);
    let cases = [
        (
            "polish-dark",
            0x005f87,
            24,
            0x5faf5f,
            0xd7af5f,
            0x5f5f87,
            0xaf5f5f,
        ),
        ("nord", 0x5e81ac, 67, 0xa3be8c, 0xebcb8b, 0xb48ead, 0xbf616a),
        (
            "catppuccin",
            0x89b4fa,
            111,
            0xa6e3a1,
            0xf9e2af,
            0xcba6f7,
            0xf38ba8,
        ),
        (
            "solarized",
            0x268bd2,
            32,
            0x859900,
            0xb58900,
            0x6c71c4,
            0xdc322f,
        ),
        (
            "tokyo-night",
            0x7aa2f7,
            111,
            0x9ece6a,
            0xe0af68,
            0xbb9af7,
            0xf7768e,
        ),
        (
            "gruvbox", 0x458588, 66, 0x98971a, 0xd79921, 0xb16286, 0xcc241d,
        ),
        (
            "catppuccin-latte",
            0x1e66f5,
            27,
            0x40a02b,
            0xdf8e1d,
            0x8839ef,
            0xd20f39,
        ),
        (
            "solarized-light",
            0x268bd2,
            32,
            0x859900,
            0xb58900,
            0x6c71c4,
            0xdc322f,
        ),
    ];
    assert_eq!(ThemeName::value_variants().len(), cases.len());
    for (name, dir, index, clean, dirty, env, error) in cases {
        let theme = name.parse::<ThemeName>().unwrap();
        assert_eq!(theme.to_string(), name);
        assert_eq!(
            theme.is_light(),
            matches!(name, "catppuccin-latte" | "solarized-light")
        );
        let p = theme.palette();
        assert_eq!(p.dir_bg, Color::hex(dir, index));
        assert_eq!(p.git_clean_bg.rgb, Color::hex(clean, 0).rgb);
        assert_eq!(p.git_dirty_bg.rgb, Color::hex(dirty, 0).rgb);
        assert_eq!(p.env_bg.rgb, Color::hex(env, 0).rgb);
        assert_eq!(p.status_err_bg.rgb, Color::hex(error, 0).rgb);
    }
    assert!("unknown".parse::<ThemeName>().is_err());
}

#[test]
fn ascii_detection_respects_explicit_overrides() {
    use ResolvedSeparator::*;
    let auto = SeparatorStyle::default();
    for (term, flag, expected) in [
        ("", "", Sharp),
        ("xterm-256color", "0", Sharp),
        ("linux", "", Ascii),
        ("dumb", "false", Ascii),
        ("screen", "1", Ascii),
        ("", "true", Ascii),
    ] {
        assert_eq!(auto.resolve_with(term, flag), expected);
        assert_eq!(SeparatorStyle::Sharp.resolve_with(term, flag), Sharp);
        assert_eq!(SeparatorStyle::Round.resolve_with(term, flag), Round);
        assert_eq!(SeparatorStyle::Ascii.resolve_with(term, flag), Ascii);
    }
    let g = Ascii.glyphs();
    assert_eq!(
        [
            g.error, g.root, g.jobs, g.branch, g.tag, g.detached, g.ahead, g.behind, g.dirty,
            g.staged, g.divider, g.ellipsis
        ],
        [
            "x", "#", "*", "@", "tag:", "#", "^", "v", "*", "+", "|", "..."
        ]
    );
}

#[test]
fn color_detection_respects_explicit_overrides() {
    use ResolvedColorMode::*;
    for (hint, expected) in [
        ("", Ansi256),
        ("256color", Ansi256),
        ("truecolor", TrueColor),
        ("x-24BIT", TrueColor),
        ("TrueColor:direct", TrueColor),
    ] {
        assert_eq!(ColorMode::default().resolve_with(hint), expected);
        assert_eq!(ColorMode::TrueColor.resolve_with(hint), TrueColor);
        assert_eq!(ColorMode::Ansi256.resolve_with(hint), Ansi256);
    }
}
