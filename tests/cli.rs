#![cfg(unix)]

mod support;

use std::{env, fs, os::unix::fs::symlink, path::Path, process::Command, time::Instant};
use support::{Fixture, git};

const BIN: &str = env!("CARGO_BIN_EXE_agnost");

fn isolated(program: &str, cwd: &Path) -> Command {
    let mut c = Command::new(program);
    c.current_dir(cwd)
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HOME", cwd)
        .env("USER", "tester")
        .env("DEFAULT_USER", "tester")
        .env("TERM", "xterm-256color")
        .env(
            "LANG",
            if cfg!(target_os = "macos") {
                "en_US.UTF-8"
            } else {
                "C.UTF-8"
            },
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    c
}

fn output(c: &mut Command) -> String {
    let out = c.output().unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{:?}: {out:?}",
        c.get_program()
    );
    String::from_utf8(out.stdout).unwrap()
}

fn zsh(dir: &Path) -> Command {
    let mut c = isolated("zsh", dir);
    c.arg("-f").env("AGNOST", BIN);
    c
}

#[test]
fn render_uses_shell_state_columns_and_explicit_overrides() {
    let mut cmd = isolated(BIN, Path::new("/"));
    cmd.env("CONDA_DEFAULT_ENV", "base")
        .env("COLUMNS", "120")
        .env("AGNOST_THEME", "nord")
        .args([
            "render",
            "--exit-code",
            "-2147483648",
            "--jobs",
            "2",
            "--duration-ms",
            "3400",
        ]);
    let full = output(&mut cmd);
    assert!(full.starts_with("%{\x1b[38;5;60m%}╭─"));
    assert!(full.ends_with("%{\x1b[38;5;131m%}❯%{\x1b[0m%} "));
    assert_eq!(full.matches('\n').count(), 1);
    for part in ["✘ -2147483648", "⚙", "base", "3.4s", "│"] {
        assert!(full.contains(part), "{full}");
    }
    cmd.args([
        "--shell",
        "raw",
        "--theme",
        "catppuccin",
        "--separator",
        "ascii",
        "--color-mode",
        "truecolor",
        "--no-conda-base",
        "--no-time",
        "--threshold-ms",
        "3401",
    ]);
    let raw = output(&mut cmd);
    assert!(raw.starts_with("\x1b[38;2;88;91;112m+-"));
    assert!(raw.contains("x -2147483648"));
    for part in ["%{", "base", "3.4s", "|"] {
        assert!(!raw.contains(part));
    }
    assert!(!output(cmd.arg("--single-line")).contains('\n'));
    let tiny = output(cmd.args(["--cols", "1"]));
    assert_eq!(tiny, "\x1b[38;2;243;139;168m>\x1b[0m ");
    assert!(
        !isolated(BIN, Path::new("/"))
            .args(["render", "--theme", "unknown"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn git_override_is_literal_and_transient_never_collects() {
    let f = Fixture::new();
    let custom = f.root.join("git with ' spaces");
    symlink(f.script("echo invoked >> ../calls; echo '? file'"), &custom).unwrap();
    let mut cmd = isolated(BIN, &f.repo);
    cmd.env("AGNOST_GIT_BIN", &custom).args([
        "render",
        "--cols",
        "120",
        "--git-timeout-ms",
        "2000",
    ]);
    assert!(output(&mut cmd).contains("main ±"));
    assert_eq!(
        output(cmd.arg("--transient")),
        "%{\x1b[38;5;78m%}❯%{\x1b[0m%} "
    );
    assert_eq!(
        output(cmd.args(["--exit-code", "127"])),
        "%{\x1b[38;5;203m%}❯%{\x1b[0m%} "
    );
    assert_eq!(
        fs::read_to_string(f.root.join("calls")).unwrap(),
        "invoked\n"
    );
    let mut live = isolated(BIN, &f.repo);
    live.env("AGNOST_GIT_BIN", "")
        .args(["render", "--git-timeout-ms", "3000"]);
    fs::write(f.repo.join("dirty"), "x").unwrap();
    assert!(output(&mut live).contains("main ±"));
    let timed_out = output(isolated(BIN, &f.repo).args(["render", "--git-timeout-ms", "0"]));
    assert!(timed_out.contains("main") && !timed_out.contains("main ±"));
}

#[test]
fn preview_is_raw_and_compares_every_theme_and_skin() {
    let mut c = isolated(BIN, Path::new("/"));
    c.env("COLUMNS", "100").args([
        "preview",
        "--separator",
        "round",
        "--color-mode",
        "truecolor",
    ]);
    let out = output(&mut c);
    assert!(!out.contains("%{"));
    assert!(out.contains("\x1b[48;2;"));
    for label in [
        "polish-dark",
        "nord",
        "catppuccin",
        "solarized",
        "sharp",
        "round",
        "ascii",
        "~/projects/agnost",
        "",
        "",
        "@ main",
    ] {
        assert!(out.contains(label), "{label}");
    }
    for sample in [
        "torch",
        "feat/async ⇡±",
        "3.4s",
        "│ 22:45",
        "✘ 127",
        "jaxson@prod",
    ] {
        assert_eq!(out.matches(sample).count(), 4);
    }
    assert!(!output(c.args(["--cols", "8"])).contains("22:45"));
}

#[test]
fn doctor_reports_capabilities_and_times_eleven_live_renders() {
    let f = Fixture::new();
    let git = f.script("echo ran >> ../calls");
    let out = output(
        isolated(BIN, &f.repo)
            .env("AGNOST_GIT_BIN", &git)
            .env("TERM", "dumb")
            .env("COLORTERM", "truecolor")
            .arg("doctor"),
    );
    for part in [
        env!("CARGO_PKG_VERSION"),
        "TERM=dumb",
        "COLORTERM=truecolor",
        "TrueColor",
        "Ascii",
        "UTF-8: yes",
        " ",
        "DEFAULT_USER=tester",
        "CONDA_CHANGEPS1=",
        "VIRTUAL_ENV_DISABLE_PROMPT=",
        "AGNOST_GIT_BIN=",
        "PATH git:",
        "Git in use:",
        "n=10",
        "min ",
        "P50 ",
        "max ",
        " ms",
    ] {
        assert!(out.contains(part), "{out}");
    }
    assert!(out.contains(git.to_str().unwrap()));
    assert!(!out.contains("Warning:"));
    assert_eq!(
        fs::read_to_string(f.root.join("calls"))
            .unwrap()
            .lines()
            .count(),
        11
    );
    if cfg!(target_os = "macos") {
        let report = output(
            isolated(BIN, &f.root)
                .env("PATH", "/usr/bin:/bin")
                .arg("doctor"),
        );
        assert!(report.contains("Warning: /usr/bin/git") && report.contains("Fast path:"));
    }
}

#[test]
fn zsh_resolves_git_once_and_passes_job_count() {
    let f = Fixture::new();
    let out = output(zsh(&f.root).env("PATH", "/usr/bin:/bin").args([
        "-c",
        r#"
        unsetopt bgnice
        eval "$("$AGNOST" init zsh --separator sharp)"
        print -r -- "$AGNOST_GIT_BIN"
        sleep 0.3 &
        _agnost_precmd
        print -rP -- "$PROMPT"
        wait
    "#,
    ]));
    assert!(out.contains("⚙"), "{out}");
    let git = out.lines().next().unwrap();
    assert!(!git.is_empty());
    if cfg!(target_os = "macos") {
        assert_ne!(git, "/usr/bin/git");
        assert!(Path::new(git).is_file());
    }
}

#[test]
fn zsh_double_source_preserves_overrides_and_forwards_options() {
    let f = Fixture::new();
    let bin = f.root.join("agnost's $(touch BAD) binary");
    fs::copy(BIN, &bin).unwrap();
    let git = f.script("echo '? file'");
    symlink(&git, f.root.join("git")).unwrap();
    let out = output(zsh(&f.repo).env("AGNOST", &bin).env("CUSTOM", &git).env("CONDA_DEFAULT_ENV", "base").args(["-c", r#"
        path=("${CUSTOM:h}" $path)
        eval "$("$AGNOST" init zsh)"
        print -r -- "$AGNOST_GIT_BIN"
        AGNOST_GIT_BIN=$CUSTOM
        eval "$("$AGNOST" init zsh --theme nord --color-mode ansi256 --separator ascii --single-line --no-time --no-conda-base --threshold-ms 10 --git-timeout-ms 0)"
        print -r -- "$precmd_functions:$preexec_functions:$CONDA_CHANGEPS1:$VIRTUAL_ENV_DISABLE_PROMPT:$AGNOST_GIT_BIN"
        COLUMNS=150
        (exit 127); _agnost_precmd
        print -rP -- "$PROMPT"
    "#]));
    assert!(!f.repo.join("BAD").exists());
    assert_eq!(out.lines().count(), 3, "{out}");
    assert_eq!(
        out.lines().next().unwrap(),
        f.root.join("git").to_str().unwrap()
    );
    assert!(out.contains(&format!(
        "_agnost_precmd:_agnost_preexec:false:1:{}",
        git.display()
    )));
    assert!(
        out.contains("x 127")
            && out.contains("@ main")
            && out.ends_with("\x1b[38;5;131m>\x1b[0m \n"),
        "{out}"
    );
    assert!(!out.contains("base") && !out.contains("main *"));
}

#[test]
fn zsh_expands_only_the_fixed_reference_and_consumes_duration_once() {
    let f = Fixture::new();
    let name = "$(echo PWNED) `touch BACKTICK` $(touch DOLLAR) $HOME 100% %F{red}";
    let branch = "topic-$(>BRANCH)-`>TICK`-$HOME-100%F{red}";
    git(&f.repo, &["branch", "-m", branch]);
    let cwd = f.repo.join(name);
    fs::create_dir(&cwd).unwrap();
    for transient in [false, true] {
        let out = output(
            zsh(&cwd)
                .env("HOME", &f.root)
                .env("CONDA_DEFAULT_ENV", "$(touch ENV)-%n")
                .env("MODE", if transient { "--transient" } else { "" })
                .args([
                    "-c",
                    r#"
            eval "$("$AGNOST" init zsh --no-time --threshold-ms 1000 $MODE)"
            [[ -o promptsubst ]] || exit 2
            COLUMNS=400
            _agnost_preexec
            [[ -n $_AGNOST_CMD_START ]] || exit 3
            # Freeze the clock for the rounding assertion. The PTY test
            # exercises the actual wall clock and live preexec hook.
            zmodload -u zsh/datetime
            EPOCHREALTIME=103.4
            _AGNOST_CMD_START=100
            (exit 127); _agnost_precmd
            [[ -z $_AGNOST_CMD_START && -z $RPROMPT && $PROMPT == '${_AGNOST_PROMPT}' ]] || exit 4
            print -rP -- "$PROMPT"
            true; _agnost_precmd
            print -rP -- "$PROMPT"
        "#,
                ]),
        );
        for marker in ["BACKTICK", "DOLLAR", "BRANCH", "TICK", "ENV"] {
            assert!(!cwd.join(marker).exists(), "executed {marker}");
        }
        for literal in [name, branch, "$(touch ENV)-%n"] {
            assert_eq!(out.matches(literal).count(), 2, "{out}");
        }
        assert_eq!(out.matches("3.4s").count(), 1, "{out}");
        assert_eq!(out.matches("✘ 127").count(), 1);
        assert!(out.contains("\x1b[38;5;203m❯") && out.contains("\x1b[38;5;78m❯"));
    }
}

#[test]
fn zle_pty_folds_submissions_without_replacing_custom_widgets() {
    let f = Fixture::new();
    fs::write(
        f.root.join(".zshrc"),
        r#"
        COLUMNS=160
        export CONDA_DEFAULT_ENV='$(echo PWNED) `touch MARK` $HOME 100%'
        eval "$("$AGNOST" init zsh --transient --no-time)"
        autoload -Uz add-zle-hook-widget
        _existing_widget() { print -rn x >> finish-count }
        add-zle-hook-widget line-finish _existing_widget
        eval "$("$AGNOST" init zsh --transient --no-time --threshold-ms 100)"
    "#,
    )
    .unwrap();
    output(zsh(&f.root).arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pty.zsh")));
}

#[test]
#[ignore = "cargo test --release --test cli end_to_end_latency -- --ignored --nocapture"]
fn end_to_end_latency() {
    let f = Fixture::new();
    let selected = output(zsh(&f.root).args([
        "-c",
        r#"eval "$("$AGNOST" init zsh)"; print -rn -- "$AGNOST_GIT_BIN""#,
    ]));
    println!("init zsh selected {selected}");
    let measure = |label: &str, dir: &Path, git: &str, dirty: bool| {
        let mut c = isolated(BIN, dir);
        c.env("AGNOST_GIT_BIN", git).args([
            "render",
            "--shell",
            "zsh",
            "--cols",
            "120",
            "--duration-ms",
            "3400",
        ]);
        let mut times = Vec::new();
        for i in 0..103 {
            let start = Instant::now();
            let result = c.output().unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            assert!(result.status.success() && result.stderr.is_empty());
            let prompt = String::from_utf8(result.stdout).unwrap();
            assert!(prompt.contains("3.4s"));
            assert_eq!(prompt.contains(" main"), dir == f.repo);
            assert_eq!(prompt.contains("main ±"), dirty, "{prompt}");
            if i >= 3 {
                times.push(ms);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{label}: n=100 min={:.3} p50={:.3} p95={:.3} max={:.3} ms",
            times[0],
            (times[49] + times[50]) / 2.0,
            times[94],
            times[99]
        );
    };
    measure("non-git", &f.root, &selected, false);
    measure("clean", &f.repo, &selected, false);
    fs::write(f.repo.join("file"), "changed").unwrap();
    measure("dirty", &f.repo, &selected, true);
    measure("dirty (PATH git)", &f.repo, "", true);
}

fn failure(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn config_discovery_template_round_trip_and_errors() {
    let f = Fixture::new();
    let home = f.root.join(".config/agnost/config.toml");
    let xdg = f.root.join("xdg");
    let alt = xdg.join("agnost/config.toml");
    let explicit = f.root.join("custom.toml");
    let mut check = isolated(BIN, &f.root);
    check
        .args(["config", "check"])
        .env("AGNOST_CONFIG", "")
        .env("XDG_CONFIG_HOME", "");
    assert!(output(&mut check).contains("Config: (none — using defaults)"));
    let template = output(
        isolated(BIN, &f.root)
            .env("AGNOST_CONFIG", &explicit)
            .env("AGNOST_THEME", "nord")
            .args(["config", "default"]),
    );
    assert!(template.contains("theme = \"polish-dark\""));
    fs::create_dir_all(home.parent().unwrap()).unwrap();
    fs::write(&home, &template).unwrap();
    assert_eq!(
        output(&mut check),
        format!("Config: {}\n{template}", home.display())
    );
    check.env("XDG_CONFIG_HOME", &xdg);
    assert!(output(&mut check).contains("(none — using defaults)"));
    fs::create_dir_all(alt.parent().unwrap()).unwrap();
    fs::write(&alt, "theme='nord'").unwrap();
    assert!(output(&mut check).contains(&alt.display().to_string()));
    check.env("AGNOST_CONFIG", &explicit);
    assert!(failure(&mut check).contains("custom.toml"));
    fs::write(&explicit, "theme='solarized'").unwrap();
    assert!(output(&mut check).contains("theme = \"solarized\""));
    check.arg("--config").arg(&alt);
    assert!(output(&mut check).contains("theme = \"nord\""));
    check
        .env("AGNOST_THEME", "catppuccin")
        .env("AGNOST_ASCII", "true");
    let resolved = output(&mut check);
    assert!(
        resolved.contains("theme = \"catppuccin\"") && resolved.contains("separator = \"ascii\"")
    );
    fs::write(&home, "# broken default\nfoo=42").unwrap();
    assert!(failure(isolated(BIN, &f.root).arg("render")).contains("config.toml:2:"));
    for args in [
        &["render"][..],
        &["init", "zsh"],
        &["preview"],
        &["doctor"],
        &["config", "check"],
    ] {
        let mut c = isolated(BIN, &f.root);
        c.args(args).arg("--config").arg(&home);
        let err = failure(&mut c);
        assert!(
            err.contains(&format!("Config: {}:2:", home.display())) && err.contains("unknown"),
            "{err}"
        );
    }
    assert!(
        failure(isolated(BIN, &f.root).args(["render", "--config", "missing.toml"]))
            .contains("missing.toml")
    );
}

#[test]
fn config_file_must_be_regular_utf8_and_at_most_256_kib() {
    let f = Fixture::new();
    let file = f.root.join("settings");
    let mut check = isolated(BIN, &f.root);
    check.args(["config", "check", "--config"]).arg(&file);
    fs::write(&file, vec![b'#'; 256 * 1024]).unwrap();
    output(&mut check);
    fs::write(&file, vec![b'#'; 256 * 1024 + 1]).unwrap();
    assert!(failure(&mut check).contains("256 KiB"));
    fs::write(&file, b"# valid\n\xff").unwrap();
    assert!(failure(&mut check).contains("settings:2: invalid UTF-8"));
    let fifo = f.root.join("fifo");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    for path in [&fifo, &f.root] {
        let mut check = isolated(BIN, &f.root);
        check.args(["config", "check", "--config"]).arg(path);
        // Never let a regression to blocking open hang the suite.
        let mut child = check.stderr(std::process::Stdio::piped()).spawn().unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed().as_secs() >= 5 {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("blocked on {}", path.display());
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = child.wait_with_output().unwrap();
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("regular file"),
            "{out:?}"
        );
    }
}

#[test]
fn segment_order_omission_empty_and_doctor_use_the_same_file() {
    let f = Fixture::new();
    let file = f.root.join("settings");
    let calls = f.root.join("calls");
    let git = f.script("echo ran >> ../calls; echo '? dirty'");
    let mut render = isolated(BIN, &f.repo);
    render
        .env("AGNOST_GIT_BIN", &git)
        .env("HOME", &f.root)
        .args(["render", "--config"])
        .arg(&file);
    fs::write(&file, "segments=['git', 'dir', 'git']\ngit_timeout_ms=2000").unwrap();
    let out = output(&mut render);
    assert!(out.find("main ±").unwrap() < out.find("~/repo").unwrap());
    fs::write(
        &file,
        "segments=['dir', 'toolchain']\n[toolchains]\nenabled=true",
    )
    .unwrap();
    let out = output(&mut render);
    assert!(!out.contains("main") && out.contains("~/repo"));
    fs::write(&file, "segments=[]\nlayout='single-line'").unwrap();
    assert_eq!(output(&mut render), "%{\x1b[38;5;78m%}❯%{\x1b[0m%} ");
    let report = output(
        isolated(BIN, &f.repo)
            .env("AGNOST_GIT_BIN", git)
            .args(["doctor", "--config"])
            .arg(&file),
    );
    assert!(
        report.contains(&format!("Config: {}", file.display()))
            && report.contains("Git in use: (disabled)")
    );
    assert_eq!(fs::read_to_string(calls).unwrap(), "ran\n");
}

#[test]
fn cli_overrides_env_over_file_and_palette_follows_selected_theme() {
    let f = Fixture::new();
    let file = f.root.join("settings");
    fs::write(&file, "theme='solarized'\nseparator='round'\ncolor_mode='truecolor'\nshow_time=false\nthreshold_ms=5\nsegments=['dir','env']\n[palette]\ndir_bg='#005F87'").unwrap();
    let mut c = isolated(BIN, &f.root);
    c.env("CONDA_DEFAULT_ENV", "base")
        .env("AGNOST_CONFIG", &file)
        .args(["render", "--shell", "raw", "--duration-ms", "1000"]);
    let out = output(&mut c);
    assert!(
        out.starts_with("\x1b[38;2;88;110;117m╭─")
            && out.contains("")
            && out.contains("1.0s")
            && !out.contains('│')
    );
    assert!(out.contains("\x1b[48;2;0;95;135m") && out.contains("base"));
    c.env("AGNOST_THEME", "nord").env("AGNOST_ASCII", "1");
    assert!(output(&mut c).starts_with("\x1b[38;2;76;86;106m+-"));
    let out = output(c.args([
        "--theme",
        "polish-dark",
        "--separator",
        "sharp",
        "--color-mode",
        "ansi256",
        "--threshold-ms",
        "2000",
        "--no-conda-base",
    ]));
    assert!(out.starts_with("\x1b[38;5;240m╭─") && out.contains("\x1b[48;5;24m"));
    assert!(!out.contains("base") && !out.contains("1.0s"));
    let preview = output(
        isolated(BIN, &f.root)
            .args(["preview", "--config"])
            .arg(file),
    );
    assert!(
        preview.contains("Separators · solarized")
            && preview.contains("\x1b[48;2;0;95;135m")
            && !preview.contains("main")
    );
}

#[test]
fn zsh_reloads_file_and_history_style_and_quotes_explicit_paths_across_cd() {
    let f = Fixture::new();
    let dir = f.root.join(".config/agnost");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.toml"), "theme='nord'\nsegments=['dir']").unwrap();
    let name = "file's $(touch BAD) config.toml";
    fs::write(f.root.join(name), "theme='catppuccin'\nsegments=['dir']").unwrap();
    let out = output(zsh(&f.root).env("CFG", name).args(["-c", r##"
        eval "$("$AGNOST" init zsh)"
        _agnost_precmd
        [[ -z $_AGNOST_TRANSIENT ]] || exit 1
        print -rP -- "$PROMPT"
        print -rl -- 'theme="solarized"' 'separator="ascii"' 'transient=true' 'segments=["dir"]' '[palette]' 'prompt_ok_fg="#005f87"' > .config/agnost/config.toml
        _agnost_precmd
        [[ $_AGNOST_TRANSIENT == *'38;5;24m'* ]] || exit 2
        print -rP -- "$PROMPT"
        eval "$("$AGNOST" init zsh --config "$CFG" --separator sharp)"
        cd repo
        _agnost_precmd
        [[ -z $_AGNOST_TRANSIENT ]] || exit 3
        print -rP -- "$PROMPT"
        print -rl -- 'theme="nord"' 'separator="ascii"' 'segments=["dir"]' > "../$CFG"
        _agnost_precmd
        print -rP -- "$PROMPT"
    "##]));
    assert!(!f.root.join("BAD").exists() && !f.repo.join("BAD").exists());
    let frames: Vec<_> = out.lines().step_by(2).collect();
    assert_eq!(frames.len(), 4, "{out}");
    for (frame, prefix) in frames.iter().zip(["60m╭─", "66m+-", "60m╭─", "60m╭─"]) {
        assert!(
            frame.starts_with(&format!("\x1b[38;5;{prefix}")) && frame.contains('~'),
            "{frame}"
        );
    }
    assert!(frames[2].contains("48;5;111m") && frames[3].contains("48;5;67m"));
}
