use agnost::{
    config::{LayoutMode, RenderOptions, ResolvedColorMode, ShellTarget},
    render::{RightPromptInfo, render, render_transient},
    segment::{Segment, SegmentKind, Span},
    style::Color,
    theme::{ASCII, GlyphSet, POLISH_DARK as P, ROUND, SHARP},
};
use unicode_width::UnicodeWidthStr;

fn options(glyphs: &GlyphSet) -> RenderOptions<'_> {
    RenderOptions {
        palette: &P,
        glyphs,
        color_mode: ResolvedColorMode::Ansi256,
        shell: ShellTarget::Raw,
        layout: LayoutMode::TwoLine,
    }
}

fn dir(text: &str) -> Segment {
    Segment::new(SegmentKind::Dir, P.dir_bg, P.dir_fg, vec![Span::new(text)])
}

fn git(text: &str) -> Segment {
    Segment::new(
        SegmentKind::Git,
        P.git_clean_bg,
        P.git_clean_fg,
        vec![Span::new(text)],
    )
}

fn info(duration: &str, clock: &str) -> RightPromptInfo {
    RightPromptInfo {
        duration: Some(duration.into()),
        clock: Some(clock.into()),
    }
}

// Decode the actual output, independently of the renderer's layout decisions.
fn visible(raw: &str) -> String {
    let mut parts = raw.split('\x1b');
    let mut text = parts.next().unwrap().to_owned();
    for part in parts {
        let (params, rest) = part.strip_prefix('[').unwrap().split_once('m').unwrap();
        assert!(params.chars().all(|c| c == ';' || c.is_ascii_digit()));
        text.push_str(rest);
    }
    text
}

#[test]
fn chains_skip_hidden_blocks_without_leaving_caps_or_gaps() {
    for (g, empty, single, chain) in [
        (&SHARP, "╭─\n╰─❯ ", "╭─ A \n╰─❯ ", "╭─ A  B  C \n╰─❯ "),
        (&ROUND, "╭─\n╰─❯ ", "╭─ A \n╰─❯ ", "╭─ A  B  C \n╰─❯ "),
        (&ASCII, "+-\n'-> ", "+-[ A >\n'-> ", "+-[ A | B > C >\n'-> "),
    ] {
        let draw = |segments: &[Segment]| visible(&render(segments, None, true, 80, &options(g)));
        assert_eq!(draw(&[]), empty);
        assert_eq!(draw(&[dir("")]), empty);
        assert_eq!(draw(&[dir("A")]), single);
        let hidden = Segment::new(SegmentKind::Context, P.context_bg, P.context_fg, vec![]);
        assert_eq!(
            draw(&[dir(""), dir("A"), hidden, dir("B"), git("C"), dir("")]),
            chain
        );
    }
}

#[test]
fn cap_colors_bridge_backgrounds_and_each_line_resets() {
    let raw = render(&[dir("A"), git("B")], None, false, 80, &options(&ROUND));
    assert!(raw.contains("\x1b[38;5;24m\x1b[48;5;24m"));
    assert!(raw.contains("\x1b[48;5;71m\x1b[38;5;24m"));
    assert!(raw.contains("\x1b[0m\x1b[38;5;71m\x1b[0m\n"));
    assert!(raw.ends_with("\x1b[38;5;203m❯\x1b[0m "));
}

#[test]
fn transitions_compare_the_actual_terminal_colors() {
    let mut b = git("B");
    b.bg = Color::hex(0x005f88, P.dir_bg.ansi256);
    let segments = [dir("A"), b];
    let mut opts = options(&SHARP);
    assert!(visible(&render(&segments, None, true, 80, &opts)).contains("A  B"));
    opts.color_mode = ResolvedColorMode::TrueColor;
    let raw = render(&segments, None, true, 80, &opts);
    assert!(visible(&raw).contains("A  B"));
    assert!(raw.contains("\x1b[48;2;0;95;136m\x1b[38;2;0;95;135m"));
}

#[test]
fn status_spans_share_background_and_restore_default_foreground() {
    let status = Segment::new(
        SegmentKind::Status,
        P.status_err_bg,
        P.status_err_fg,
        vec![
            Span::new("✘ 127 "),
            Span::colored("#", P.root_fg),
            Span::new(" "),
            Span::colored("⚙", P.jobs_fg),
        ],
    );
    let raw = render(&[status], None, false, 80, &options(&SHARP));
    assert_eq!(raw.matches("\x1b[48;").count(), 1);
    assert!(raw.contains(
        "\x1b[48;5;131m \x1b[38;5;255m✘ 127 \x1b[38;5;221m#\x1b[38;5;255m \x1b[38;5;110m⚙ "
    ));
}

#[test]
fn zsh_wraps_every_sgr_but_only_doubles_literal_percent_signs() {
    let segments = [dir("~/测试/项目%F"), git("feat%1%{test%}")];
    let right = info("3%", "12:05");
    for mode in [ResolvedColorMode::Ansi256, ResolvedColorMode::TrueColor] {
        let mut opts = options(&ROUND);
        opts.color_mode = mode;
        let raw = render(&segments, Some(&right), true, 65, &opts);
        opts.shell = ShellTarget::Zsh;
        let zsh = render(&segments, Some(&right), true, 65, &opts);
        let mut expected = String::new();
        for part in raw.split('\x1b').skip(1) {
            let (params, text) = part.split_once('m').unwrap();
            expected.push_str(&format!("%{{\x1b{params}m%}}{}", text.replace('%', "%%")));
        }
        assert_eq!(zsh, expected);
        assert!(zsh.contains("feat%%1%%{test%%}"));
        assert!(zsh.contains("~/测试/项目%%F"));
        assert_eq!(visible(&raw).lines().next().unwrap().width(), 64);
    }
}

#[test]
fn real_zsh_expansion_matches_raw_output_when_zsh_is_installed() {
    // Feed the prompt through a parameter, not as shell source. Even with
    // PROMPT_SUBST the contents of the parameter must only expand once.
    let segments = [dir("~/测试/%F{red}"), git("feat%1%{x%}$(printf oops)$USER")];
    let right = info("3s", "12:05");
    let mut opts = options(&ROUND);
    let raw = render(&segments, Some(&right), true, 80, &opts);
    opts.shell = ShellTarget::Zsh;
    let result = std::process::Command::new("zsh")
        .args([
            "-f",
            "-c",
            r#"setopt promptsubst; print -rnP -- '${1}'"#,
            "agnost",
        ])
        .arg(render(&segments, Some(&right), true, 80, &opts))
        .output();
    let output = match result {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        other => other.unwrap(),
    };
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), raw);
}

#[test]
fn unicode_sequences_across_spans_and_custom_transition_widths_are_measured_together() {
    let mut a = dir("ل");
    a.spans.push(Span::colored("ا", P.jobs_fg));
    let glyphs = GlyphSet {
        same_bg: "::",
        ..SHARP
    };
    let raw = render(
        &[a, dir("B")],
        Some(&info("", "12:00")),
        true,
        40,
        &options(&glyphs),
    );
    let text = visible(&raw);
    let first = text.lines().next().unwrap();
    assert!(first.contains("لا :: B"));
    assert_eq!(first.width(), 39);
}

#[test]
fn cjk_and_control_characters_use_the_sanitized_plain_width() {
    for g in [&SHARP, &ROUND, &ASCII] {
        let raw = render(
            &[dir("~/测试/项目"), git("a\n\t\x1b[31m")],
            Some(&info("3s", "11:00")),
            true,
            65,
            &options(g),
        );
        let text = visible(&raw);
        let first = text.lines().next().unwrap();
        assert!(first.contains("~/测试/项目"));
        assert!(first.contains("a???[31m"));
        assert_eq!(first.width(), 64);
        assert!(first.ends_with(&format!("3s {} 11:00", g.divider)));
        assert!(raw.contains("\x1b[0m\n"));
        assert_eq!(text.lines().count(), 2);
    }
}

#[test]
fn responsive_layout_folds_both_blocks_then_clock_then_duration() {
    let mut path = dir("~/workspace/rust/projects/long/a/b/c");
    path.short_spans = Some(vec![Span::new("…/a/b/c")]);
    let mut branch = git("feat%1/a-very-long-branch-name");
    branch.short_spans = Some(vec![Span::colored("feat%1…", P.jobs_fg)]);
    let segments = [path, branch];
    let right = info("12h 34m 56.78s", "12:34");
    for (columns, compact, suffix) in [
        (120, false, "12h 34m 56.78s │ 12:34"),
        (65, true, "12h 34m 56.78s │ 12:34"),
        (45, true, "12h 34m 56.78s"),
        (25, true, ""),
    ] {
        let raw = render(&segments, Some(&right), true, columns, &options(&SHARP));
        let text = visible(&raw);
        let first = text.lines().next().unwrap();
        let prefix = if compact {
            "╭─ …/a/b/c  feat%1… "
        } else {
            "╭─ ~/workspace/rust/projects/long/a/b/c  feat%1/a-very-long-branch-name "
        };
        assert_eq!(first.strip_prefix(prefix).unwrap().trim_start(), suffix);
        if suffix.is_empty() {
            assert_eq!(first, prefix);
        } else {
            assert_eq!(first.width(), columns - 1);
        }
    }
}

#[test]
fn optional_right_fields_have_no_orphan_divider_or_trailing_padding() {
    for (right, expected) in [
        (info("", ""), "╭─ A "),
        (info("", "12:00"), "╭─ A   12:00"),
        (info("2s", ""), "╭─ A      2s"),
        (info("2s", "12:00"), "╭─ A      2s"),
    ] {
        let raw = render(&[dir("A")], Some(&right), true, 14, &options(&SHARP));
        assert_eq!(visible(&raw).lines().next().unwrap(), expected);
    }
}

#[test]
fn compact_hidden_middle_block_reconnects_its_neighbors() {
    let mut hidden = git("long-branch-name");
    hidden.short_spans = Some(vec![]);
    let raw = render(
        &[dir("A"), hidden, dir("B")],
        None,
        true,
        13,
        &options(&ROUND),
    );
    assert_eq!(visible(&raw), "╭─ A  B \n╰─❯ ");
}

#[test]
fn overflow_respects_priority_and_bounds_even_impossibly_small_widths() {
    let segments = [dir("项目"), git("main")];
    let raw = render(&segments, None, true, 10, &options(&SHARP));
    assert_eq!(visible(&raw), "╭─ 项目 \n╰─❯ ");
    let raw = render(
        &[dir(&"长".repeat(100)), git("main")],
        None,
        true,
        10,
        &options(&SHARP),
    );
    assert_eq!(visible(&raw), "╭─ main \n╰─❯ ");
    for g in [&SHARP, &ROUND, &ASCII] {
        for columns in 0usize..80 {
            let raw = render(
                &segments,
                Some(&info("1s", "12:00")),
                true,
                columns,
                &options(g),
            );
            let text = visible(&raw);
            assert!(text.split_once('\n').unwrap().0.width() <= columns.saturating_sub(1));
        }
    }
}

#[test]
fn single_line_and_transient_leave_the_cursor_after_the_prompt() {
    let mut opts = options(&SHARP);
    opts.layout = LayoutMode::SingleLine;
    let raw = render(&[dir("src")], Some(&info("3s", "12:00")), true, 80, &opts);
    assert_eq!(visible(&raw), " src  ❯ ");
    assert_eq!(render_transient(true, &opts), "\x1b[38;5;78m❯\x1b[0m ");
    opts.shell = ShellTarget::Zsh;
    opts.glyphs = &ASCII;
    assert_eq!(
        render_transient(false, &opts),
        "%{\x1b[38;5;203m%}>%{\x1b[0m%} "
    );
    assert_eq!(
        render(&[], None, false, 80, &opts),
        render_transient(false, &opts)
    );
}

#[test]
fn bash_marks_every_sgr_and_fish_matches_raw_in_both_layouts() {
    let segments = [dir("~/$HOME/\\u/100%测试\x01\x02"), git("$(command)\x1b")];
    for layout in [LayoutMode::TwoLine, LayoutMode::SingleLine] {
        for mode in [ResolvedColorMode::Ansi256, ResolvedColorMode::TrueColor] {
            let mut opts = options(&ROUND);
            opts.layout = layout;
            opts.color_mode = mode;
            let draw =
                |o: &RenderOptions<'_>| render(&segments, Some(&info("3s", "12:05")), false, 90, o);
            let raw = draw(&opts);
            assert!(raw.contains("~/$HOME/\\u/100%测试??") && raw.contains("$(command)?"));
            opts.shell = ShellTarget::Fish;
            assert_eq!(draw(&opts), raw);
            opts.shell = ShellTarget::Bash;
            let mut expected = String::new();
            for part in raw.split('\x1b').skip(1) {
                let (params, text) = part.split_once('m').unwrap();
                expected.push_str(&format!("\x01\x1b{params}m\x02{text}"));
            }
            assert_eq!(draw(&opts), expected);
            assert!(render_transient(true, &opts).ends_with("\x01\x1b[0m\x02 "));
        }
    }
}
