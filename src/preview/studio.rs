use std::{fmt::Write, io};

use agnost::{
    collect::{CollectInput, CollectMode, PromptFacts},
    config::{LayoutMode, RenderOptions, ShellTarget},
    render::{render, render_transient},
    user_config::UserConfig,
};
use clap::ValueEnum;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(super) struct Workspace {
    input: CollectInput,
    facts: PromptFacts,
}

impl Workspace {
    pub fn capture(config: &UserConfig) -> io::Result<Self> {
        // Capture even initially hidden values so toggling never needs a probe.
        // Keep the user's segment allowlist, detection order and time budgets.
        let mut all = config.clone();
        all.toolchains.enabled = true;
        all.show_time = true;
        let mut input = CollectInput::from_process_with(all)?;
        input.mode = CollectMode::Preview;
        let facts = PromptFacts::capture(&input);
        Ok(Self { input, facts })
    }

    fn preview(&self, config: &UserConfig, opts: &RenderOptions<'_>, cols: usize) -> String {
        let mut input = self.input.clone();
        input.show_time = config.show_time;
        input.show_conda_base = config.show_conda_base;
        input.toolchains.enabled = config.toolchains.enabled;
        let state = self.facts.materialize(&input, opts);
        render(
            &state.segments,
            Some(&state.right),
            state.last_exit_ok,
            cols,
            opts,
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Redraw,
    Ignore,
    Save,
    Cancel,
}

pub(super) struct Studio {
    initial: UserConfig,
    pub config: UserConfig,
}

fn cycle<T: ValueEnum + Copy + PartialEq>(value: &mut T, step: isize) {
    let values = T::value_variants();
    let index = values.iter().position(|v| v == value).unwrap();
    *value = values[(index as isize + step).rem_euclid(values.len() as isize) as usize];
}

impl Studio {
    pub fn new(config: UserConfig) -> Self {
        Self {
            initial: config.clone(),
            config,
        }
    }

    pub fn key(&mut self, key: char) -> Action {
        let c = &mut self.config;
        match key {
            'k' => cycle(&mut c.theme, -1),
            'j' => cycle(&mut c.theme, 1),
            'h' => cycle(&mut c.separator, -1),
            'l' | '\t' => cycle(&mut c.separator, 1),
            'm' => {
                c.layout = match c.layout {
                    LayoutMode::TwoLine => LayoutMode::SingleLine,
                    LayoutMode::SingleLine => LayoutMode::TwoLine,
                }
            }
            't' => c.transient = !c.transient,
            'v' => c.toolchains.enabled = !c.toolchains.enabled,
            'b' => c.show_conda_base = !c.show_conda_base,
            'c' => c.show_time = !c.show_time,
            'p' if self.initial.palette.iter().next().is_some() => {
                c.palette = if c.palette == self.initial.palette {
                    Default::default()
                } else {
                    self.initial.palette.clone()
                };
            }
            'r' => c.clone_from(&self.initial),
            '\r' | '\n' | 's' => return Action::Save,
            'q' | '\x1b' | '\x03' => return Action::Cancel,
            _ => return Action::Ignore,
        }
        Action::Redraw
    }

    pub fn frame(&self, workspace: &Workspace, target: &str, cols: usize, rows: usize) -> String {
        let c = &self.config;
        let palette = c.palette.apply(c.theme);
        let opts = c.options(&palette, ShellTarget::Raw);
        let badge = if c.theme.is_light() { "light" } else { "dark" };
        let width = cols.saturating_sub(1);
        let narrow = width < 74;
        let heading = |s: &str| format!("\x1b[1m{}\x1b[0m", clip(s, width));
        let mut lines = vec![heading(&format!("cols: {cols}   agnost · Theme Studio"))];
        let mut text = |line: &str| lines.push(clip(line, width).to_owned());
        let separator = c.separator.to_possible_value().unwrap();
        let layout = c.layout.to_possible_value().unwrap();
        if narrow {
            let toggle = |on| if on { "+" } else { "-" };
            text(&format!("{} [{badge}]", c.theme));
            text(&format!("{}   {}", separator.get_name(), layout.get_name()));
            text(&format!(
                "t{} v{} b{} c{}",
                toggle(c.transient),
                toggle(c.toolchains.enabled),
                toggle(c.show_conda_base),
                toggle(c.show_time)
            ));
        } else {
            text(&format!(
                "{} [{badge}]   separator: {}   layout: {}",
                c.theme,
                separator.get_name(),
                layout.get_name()
            ));
            text(&format!(
                "transient: {}   toolchains: {}   conda_base: {}   show_time: {}",
                c.transient, c.toolchains.enabled, c.show_conda_base, c.show_time
            ));
        }
        if self.initial.palette.iter().next().is_some() {
            let active = c.palette == self.initial.palette;
            if narrow {
                text(if active {
                    "p [palette] active"
                } else {
                    "p [palette] off: save clears"
                });
            } else {
                let state = if active {
                    "active"
                } else {
                    "off (save clears overrides)"
                };
                text(&format!("custom [palette] overrides: {state}   p toggle"));
            }
        }
        if rows >= 24 {
            lines.push(String::new());
        }
        lines.push(heading("Current Workspace"));
        let live = workspace.preview(c, &opts, cols);
        lines.extend(live.split('\n').map(str::to_owned));
        if c.transient && width >= 12 {
            lines.push(format!("{}git status", render_transient(true, &opts)));
        }
        if rows >= 24 {
            lines.push(String::new());
        }
        lines.push(heading("Scenario Showcase"));
        for (label, example) in ["1  Daily", "2  Dirty + slow", "3  Remote error"]
            .into_iter()
            .zip(super::examples(c, &opts, cols, true))
        {
            lines.push(clip(label, width).to_owned());
            lines.extend(example.split('\n').map(str::to_owned));
        }
        let footer = if narrow || rows < 10 {
            [
                "s save  q cancel  r reset",
                "kj theme  hl skin  m layout",
                target,
            ]
        } else {
            [
                "↑↓ k/j theme   ←→ h/l Tab separator   m layout   t transient",
                "v tools   b base   c clock   r reset   Enter/s save   q/Esc/^C cancel",
                target,
            ]
        };
        let mut out = String::from("\x1b[H\x1b[2J\x1b[0m");
        let footer_rows = footer.len().min(rows.saturating_sub(2));
        lines.truncate(rows - footer_rows);
        out.push_str(&lines.join("\r\n"));
        for (i, line) in footer.iter().take(footer_rows).enumerate() {
            write!(
                out,
                "\x1b[{};1H{}",
                rows - footer_rows + i + 1,
                clip(line, width)
            )
            .unwrap();
        }
        out
    }
}

// Prompt lines are bounded by the renderer. Clip only plain UI text, never SGR.
fn clip(line: &str, width: usize) -> &str {
    if line.width() <= width {
        return line;
    }
    let mut used = 0;
    for (i, ch) in line.char_indices() {
        used += ch.width().unwrap_or(0);
        if used > width {
            return &line[..i];
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use agnost::config::{ColorMode, SeparatorStyle, ThemeName};
    use std::path::Path;

    #[test]
    fn wrap_toggle_reset_and_exit_actions() {
        let initial = UserConfig::parse(
            Path::new("config"),
            "sync=true\n[palette]\ndir_bg='#010203'",
        )
        .unwrap();
        let mut s = Studio::new(initial.clone());
        s.key('k');
        assert_eq!(s.config.theme, ThemeName::SolarizedLight);
        for theme in ThemeName::value_variants() {
            assert_eq!(s.key('j'), Action::Redraw);
            assert_eq!(&s.config.theme, theme);
        }
        s.key('h');
        assert_eq!(s.config.separator, SeparatorStyle::Ascii);
        for (key, style) in "l\tll".chars().zip(SeparatorStyle::value_variants()) {
            s.key(key);
            assert_eq!(&s.config.separator, style);
        }
        for key in "mtvbcp".chars() {
            assert_eq!(s.key(key), Action::Redraw);
        }
        assert_eq!(s.config.layout, LayoutMode::SingleLine);
        assert!(s.config.transient && s.config.toolchains.enabled);
        assert!(!s.config.show_conda_base && !s.config.show_time);
        assert_eq!(s.config.palette, Default::default());
        s.key('p');
        assert_eq!(s.config.palette, initial.palette);
        s.key('p');
        s.key('r');
        assert_eq!(s.config, initial);
        for key in ['s', '\r', '\n'] {
            assert_eq!(s.key(key), Action::Save);
        }
        for key in ['q', '\x03', '\x1b'] {
            assert_eq!(s.key(key), Action::Cancel);
        }
        assert_eq!(s.key('猫'), Action::Ignore);
        assert_eq!(Studio::new(UserConfig::default()).key('p'), Action::Ignore);
    }

    #[test]
    fn frame_reuses_hidden_facts_and_restyles_both_previews() {
        let mut config = UserConfig::parse(
            Path::new("config"),
            "theme='solarized-light'\nseparator='sharp'\n[palette]\ndir_bg='#010203'",
        )
        .unwrap();
        config.color_mode = ColorMode::TrueColor;
        let mut s = Studio::new(config);
        let input = CollectInput {
            cwd: "/workspace/猫".into(),
            clock: Some("12:34".into()),
            conda_default_env: Some("base".into()),
            segments: vec![
                agnost::segment::SegmentKind::Dir,
                agnost::segment::SegmentKind::Env,
            ],
            ..Default::default()
        };
        let w = Workspace {
            facts: PromptFacts::capture(&input),
            input,
        };
        let frame = |s: &Studio| s.frame(&w, "test.toml", 120, 24);
        let first = frame(&s);
        for part in [
            "solarized-light [light]",
            "overrides: active",
            "/workspace/猫",
            "12:34",
            "✘ 127",
            "user@prod",
            "3.4s",
            "test.toml",
        ] {
            assert!(first.contains(part), "{part}");
        }
        assert_eq!(first.matches("\x1b[48;2;1;2;3m").count(), 4);
        for key in "pjllbcvt".chars() {
            s.key(key);
        }
        let second = frame(&s);
        assert!(second.contains("polish-dark [dark]") && second.contains("git status"));
        assert!(second.contains("rs 1.99 / node 22.11 / go 1.24"));
        for part in ["\x1b[48;2;1;2;3m", "12:34", "22:45", "✘", "mbase "] {
            assert!(!second.contains(part), "{part}");
        }
        s.key('r');
        assert_eq!(frame(&s), first);
        assert_eq!(clip("foo猫", 4), "foo");
    }
}
