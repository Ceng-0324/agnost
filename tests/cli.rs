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
