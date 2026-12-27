use std::{
    env,
    fmt::Write,
    hint::black_box,
    io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use agnost::{
    cache,
    collect::{CollectInput, CollectMode},
    config::ShellTarget,
    segment::SegmentKind,
    user_config::UserConfig,
};

use crate::{CLT_GIT, XCODE_GIT, columns, live};

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn resolve(program: &Path) -> Option<PathBuf> {
    if program.components().count() > 1 {
        return executable(program).then(|| program.to_owned());
    }
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|path| executable(path))
}

fn developer_git() -> Option<PathBuf> {
    [CLT_GIT, XCODE_GIT]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| executable(p))
        .or_else(|| {
            let out = Command::new("/usr/bin/xcrun")
                .args(["--find", "git"])
                .output()
                .ok()?;
            let path = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
            (out.status.success() && executable(&path)).then_some(path)
        })
}

fn setting(key: &str) -> String {
    env::var(key)
        .unwrap_or_else(|_| "(unset)".into())
        .replace(char::is_control, "?")
}

pub fn report(config: UserConfig) -> io::Result<String> {
    let palette = config.palette.apply(config.theme);
    let opts = config.options(&palette, ShellTarget::Zsh);
    let cols = columns(None, 80);
    let mut out = format!(
        "agnost {}  {}\nConfig: {}\n",
        env!("CARGO_PKG_VERSION"),
        env::current_exe()?.display(),
        config.source()
    );
    writeln!(
        out,
        "TERM={}  COLORTERM={}  color={:?}  separator={:?}",
        setting("TERM"),
        setting("COLORTERM"),
        opts.color_mode,
        config.separator.resolve()
    )
    .unwrap();
    writeln!(
        out,
        "Zsh init default: {}",
        if config.sync {
            "sync (Full)"
        } else {
            "async (Fast + conditional Full in ZLE; --sync to disable)"
        }
    )
    .unwrap();
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "C".into());
    let utf8 = locale
        .to_ascii_lowercase()
        .replace('-', "")
        .contains("utf8");
    writeln!(
        out,
        "Locale: {}  UTF-8: {}",
        locale.replace(char::is_control, "?"),
        if utf8 { "yes" } else { "no (check locale)" }
    )
    .unwrap();
    out.push_str("Glyphs:      ◈ ➦ ✘ ⚙ ⇡ ⇣ ± ✚ ╭─ ╰─❯ │\n");
    for key in [
        "DEFAULT_USER",
        "CONDA_CHANGEPS1",
        "VIRTUAL_ENV_DISABLE_PROMPT",
        "AGNOST_GIT_BIN",
    ] {
        writeln!(out, "{key}={}", setting(key)).unwrap();
    }
    let mut input = CollectInput::from_process_with(config)?;
    writeln!(
        out,
        "Cache: {} ({})",
        input
            .cache_dir
            .display()
            .to_string()
            .replace(char::is_control, "?"),
        if cache::is_secure(&input.cache_dir) {
            "secure"
        } else {
            "unsafe or unavailable; disabled"
        }
    )
    .unwrap();
    let path_git = resolve(Path::new("git"));
    let git_enabled = input.segments.contains(&SegmentKind::Git);
    let selected = git_enabled.then(|| resolve(&input.git_program)).flatten();
    let display = |p: Option<PathBuf>| {
        p.map_or_else(
            || "(not found)".to_string(),
            |p| p.display().to_string().replace(char::is_control, "?"),
        )
    };
    writeln!(out, "PATH git: {}", display(path_git)).unwrap();
    if cfg!(target_os = "macos") && selected.as_deref() == Some(Path::new("/usr/bin/git")) {
        out.push_str("Warning: /usr/bin/git is the macOS developer tools stub. Use `agnost init zsh` or set AGNOST_GIT_BIN.\n");
        writeln!(out, "Fast path: {}", display(developer_git())).unwrap();
    }
    if git_enabled {
        writeln!(out, "Git in use: {}", display(selected)).unwrap();
    } else {
        out.push_str("Git in use: (disabled)\n");
    }
    // Populate valid snapshots before timing the Fast hit path.
    for mode in [CollectMode::Full, CollectMode::Fast] {
        input.mode = mode;
        let run = || black_box(live(&input, &opts, cols));
        run();
        let mut times = [0.0; 10];
        for ms in &mut times {
            let start = Instant::now();
            run();
            *ms = start.elapsed().as_secs_f64() * 1000.0;
        }
        times.sort_by(f64::total_cmp);
        writeln!(
            out,
            "{mode:?} collect + render (1 warmup, n=10): min {:.3} / P50 {:.3} / max {:.3} ms",
            times[0],
            (times[4] + times[5]) / 2.0,
            times[9]
        )
        .unwrap();
    }
    Ok(out)
}
