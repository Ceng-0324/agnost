#![cfg(unix)]

#[path = "cli/preview.rs"]
mod preview;
#[path = "cli/shells.rs"]
mod shells;
mod support;

use std::{env, fs, os::unix::fs::symlink, path::Path, process::Command, time::Instant};
use support::{Fixture, UTF8_LOCALE, git};

const BIN: &str = env!("CARGO_BIN_EXE_agnost");

fn isolated(program: &str, cwd: &Path) -> Command {
    let mut c = Command::new(program);
    c.env_clear();
    // Keep snapshots outside the worktree even for tests launched in subdirs.
    if let Some(root) = cwd.ancestors().find(|d| d.join("repo/.git").is_dir()) {
        c.env("AGNOST_CACHE_DIR", root.join("cache"));
    }
    c.current_dir(cwd)
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HOME", cwd)
        .env("USER", "tester")
        .env("DEFAULT_USER", "tester")
        .env("TERM", "xterm-256color")
        .env("LANG", UTF8_LOCALE)
        .env("LC_ALL", UTF8_LOCALE)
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
    let fd_dir = ["/proc/self/fd", "/dev/fd"]
        .into_iter()
        .find(|dir| Path::new(dir).is_dir())
        .expect("Zsh FD checks require /proc/self/fd or /dev/fd");
    c.arg("-f").env("AGNOST", BIN).env("FD_DIR", fd_dir);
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
        "tokyo-night",
        "gruvbox",
        "catppuccin-latte",
        "solarized-light",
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
        assert_eq!(out.matches(sample).count(), 8);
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
        "Cache:",
        "(secure)",
        "Zsh init default: async",
        "Fast collect + render",
        "Full collect + render",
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

fn async_pty(case: &str) {
    let f = Fixture::new();
    fs::write(f.repo.join("file"), "changed").unwrap();
    let slow_git = f.script(
        r#"
        echo started >> "$HOME/git-calls"
        case "$CASE" in
            typing|race|duration)
                while [ ! -f "$HOME/release-git" ]; do sleep 0.01; done ;;
        esac
        exec git "$@"
        "#,
    );
    // Interpose only on render. Log the PID before exec so even a zombie
    // process substitution can be detected without ps or /proc.
    let wrapper = f.root.join("trace");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
echo "$$ $*" >> "$HOME/calls"
exec "$AGNOST" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::metadata(&slow_git).unwrap().permissions()).unwrap();
    let init = output(isolated(BIN, &f.root).args([
        "init",
        "zsh",
        "--no-time",
        "--threshold-ms",
        "50",
        "--git-timeout-ms",
        "3000",
    ]));
    fs::write(
        f.root.join("init.zsh"),
        init.replace(
            &format!("'{}'", BIN.replace('\'', "'\\''")),
            "\"$HOME/trace\"",
        ),
    )
    .unwrap();
    fs::write(
        f.root.join(".zshrc"),
        r#"
        COLUMNS=160
        bindkey -e
        source "$HOME/init.zsh"
        # Observe ZLE completions, including those which intentionally don't redraw.
        functions[_real_cb]=$functions[_agnost_async_cb]
        _agnost_async_cb() {
          _real_cb "$@"
          [[ -n $_AGNOST_ASYNC_FD ]] || print -r -- "$_AGNOST_GEN" >> "$HOME/done"
        }
        _audit() {
          local -a fds=( "$FD_DIR"/*(N) )
          (( $#fds > 0 )) || exit 1
          print -r -- "$#fds:$_AGNOST_LINE_FINISHED:$_AGNOST_ASYNC_FD" >> "$HOME/audit"
        }
        add-zsh-hook preexec _audit
        "#,
    )
    .unwrap();
    output(
        zsh(&f.root)
            .env("AGNOST_GIT_BIN", slow_git)
            .env("CASE", case)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pty.zsh")),
    );
}

#[test]
fn zle_pty_instant_frame_mid_typing_cursor_and_cached_no_repaint() {
    async_pty("typing");
}

#[test]
fn zle_pty_rapid_cd_cancels_stale_refresh() {
    async_pty("race");
}

#[test]
fn zle_pty_preserves_failing_exit_and_duration_on_repaint() {
    async_pty("duration");
}

#[test]
fn zle_pty_zero_extra_spawns_and_no_fd_or_process_leaks() {
    async_pty("leaks");
}

#[test]
fn zle_pty_sync_config_and_snapshot_only_override() {
    async_pty("sync");
    let f = Fixture::new();
    assert!(
        failure(isolated(BIN, &f.root).args(["init", "zsh", "--sync", "--fast"]))
            .contains("--fast")
    );
}

#[test]
fn zsh_callback_handles_split_utf8_invalid_frames_stale_state_and_reinit() {
    let f = Fixture::new();
    output(zsh(&f.root).args([
        "-c",
        r#"
        init=$("$AGNOST" init zsh --transient)
        eval "$init"
        zmodload zsh/system || exit 1
        _agnost_precmd
        original=$_AGNOST_PROMPT
        prefix=$_AGNOST_TRANSIENT
        # Force short reads even in the middle of a multibyte character.
        sysread() { builtin sysread -i "$2" -t 0 -s 1 "$argv[-1]" }
        attach() {
          print -rn -- "$1" > payload
          exec {_AGNOST_ASYNC_FD}<payload
          _AGNOST_ASYNC_GEN=$_AGNOST_GEN
          zle -F $_AGNOST_ASYNC_FD _agnost_async_cb
        }
        drain() {
          repeat 4096; do
            [[ -n $_AGNOST_ASYNC_FD ]] || break
            _agnost_async_cb $_AGNOST_ASYNC_FD
          done
          [[ -z $_AGNOST_ASYNC_FD && -z $_AGNOST_ASYNC_BUF && -z $(zle -FL) ]] || exit 2
        }
        frame=$'\n第一行\n第二行'"$prefix"
        for invalid in '' 'missing header' $'\n' $'\npartial' stale finished; do
          case $invalid in
            stale) attach "$frame"; (( ++_AGNOST_GEN )) ;;
            finished) attach "$frame"; _AGNOST_LINE_FINISHED=1 ;;
            *) attach "$invalid" ;;
          esac
          drain
          [[ $_AGNOST_PROMPT == "$original" && $_AGNOST_TRANSIENT == "$prefix" ]] || exit 3
        done
        _AGNOST_LINE_FINISHED=0
        attach "$frame"
        exec {other}<payload
        [[ -e $FD_DIR/$other && -e $FD_DIR/$_AGNOST_ASYNC_FD ]] || exit 4
        zle -F $other _agnost_async_cb
        _agnost_async_cb $other
        [[ -n $_AGNOST_ASYNC_FD && ! -e $FD_DIR/$other ]] || exit 4
        drain
        [[ $_AGNOST_PROMPT == "${frame#*$'\n'}" && -z $_AGNOST_TRANSIENT ]] || exit 5
        attach "$frame"
        old=$_AGNOST_ASYNC_FD
        before=$_AGNOST_GEN
        _agnost_async_cb $old
        [[ -n $_AGNOST_ASYNC_BUF ]] || exit 6
        eval "$init"
        [[ -z $_AGNOST_ASYNC_BUF && -z $_AGNOST_ASYNC_FD && ! -e $FD_DIR/$old &&
           -z $(zle -FL) && $_AGNOST_GEN == $before ]] || exit 7
    "#,
    ]));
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
            "--zsh-frame",
            "--cols",
            "120",
            "--duration-ms",
            "3400",
        ]);
        c.env("AGNOST_CACHE_DIR", f.root.join("cache"));
        for mode in ["Full", "Fast"] {
            if mode == "Fast" {
                c.args(["--fast", "--with-refresh-hint"]);
            }
            let mut times = Vec::new();
            for i in 0..103 {
                let start = Instant::now();
                let result = c.output().unwrap();
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                assert!(result.status.success() && result.stderr.is_empty());
                let prompt = String::from_utf8(result.stdout).unwrap();
                let header = match mode {
                    "Fast" if dir == f.repo => "1\n\n",
                    "Fast" => "0\n\n",
                    _ => "\n",
                };
                assert!(prompt.starts_with(header));
                assert!(prompt.contains("3.4s"));
                assert_eq!(prompt.contains(" main"), dir == f.repo);
                assert_eq!(prompt.contains("main ±"), dirty, "{prompt}");
                if i >= 3 {
                    times.push(ms);
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{mode} {label}: n=100 min={:.3} p50={:.3} p95={:.3} max={:.3} ms",
                times[0],
                (times[49] + times[50]) / 2.0,
                times[94],
                times[99]
            );
        }
    };
    measure("non-git", &f.root, &selected, false);
    measure("clean", &f.repo, &selected, false);
    fs::write(f.repo.join("file"), "changed").unwrap();
    measure("dirty", &f.repo, &selected, true);
    measure("dirty (PATH git)", &f.repo, "", true);
    for i in 1..5000 {
        fs::write(f.repo.join(format!("tracked-{i}")), "hello\n").unwrap();
    }
    git(&f.repo, &["add", "."]);
    git(&f.repo, &["commit", "-m", "5000 tracked files"]);
    assert_eq!(git(&f.repo, &["ls-files"]).lines().count(), 5000);
    fs::write(f.repo.join("file"), "changed again").unwrap();
    measure("dirty (5000 tracked)", &f.repo, &selected, true);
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

// Never let a regression to blocking open hang the suite. Only for small outputs.
fn bounded_output(cmd: &mut Command) -> std::process::Output {
    use std::process::Stdio;
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed().as_secs() >= 5 {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("blocked on {cmd:?}");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    child.wait_with_output().unwrap()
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
        let out = bounded_output(&mut check);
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

fn tool_project(f: &Fixture, script: &str) {
    let shim = f.script(script);
    for (tool, marker) in [
        ("rustc", "Cargo.toml"),
        ("node", "package.json"),
        ("go", "go.mod"),
    ] {
        symlink(&shim, f.root.join(tool)).unwrap();
        fs::write(f.repo.join(marker), "").unwrap();
    }
}

fn tool_render(f: &Fixture) -> Command {
    let mut cmd = isolated(BIN, &f.repo);
    cmd.env("PATH", &f.root)
        .env("AGNOST_GIT_BIN", f.root.join("mock-git"))
        .env("CALLS", f.root.join("calls"))
        .env("AGNOST_CONFIG", f.root.join("settings"))
        .args([
            "render",
            "--with-refresh-hint",
            "--cols",
            "150",
            "--no-time",
            "--color-mode",
            "truecolor",
        ]);
    cmd
}

const SHIM: &str = r#"
    echo "${0##*/} $1" >> "$CALLS"
    case "${0##*/} $1" in
      'mock-git --no-optional-locks') echo '? changed';;
      'rustc --version') echo 'rustc 1.99.1 (test)';;
      'node -v') echo 'v22.11.0';;
      'go version') echo 'go version go1.24.2 darwin/arm64';;
      *) exit 1;;
    esac
"#;

#[test]
fn fast_zero_subprocesses_on_miss_and_hit_and_live_palette_reload() {
    let f = Fixture::new();
    let settings = f.root.join("settings");
    let calls = f.root.join("calls");
    let config = "git_timeout_ms=3000\n[toolchains]\ntimeout_ms=3000\n[palette]\ngit_dirty_bg='#123456'\ntoolchain_bg='#030405'";
    fs::write(&settings, config).unwrap();
    tool_project(&f, SHIM);
    let mut full = tool_render(&f);
    full.arg("--toolchains");
    let mut fast = tool_render(&f);
    fast.args(["--toolchains", "--fast"]);
    let cold = output(&mut fast);
    assert!(
        cold.starts_with("1\n")
            && cold.contains("main")
            && !cold.contains('±')
            && !cold.contains("rs 1.")
    );
    assert!(!calls.exists());
    let live = output(&mut full);
    assert!(
        live.starts_with("0\n")
            && live.contains("main ±")
            && live.contains("rs 1.99 · node 22.11 · go 1.24"),
        "{live}"
    );
    assert!(live.contains("48;2;18;52;86m") && live.contains("48;2;3;4;5m"));
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 4);
    fs::remove_file(&calls).unwrap();
    assert_eq!(output(&mut fast), live.replacen("0\n", "1\n", 1));
    fs::write(&settings, config.replace("123456", "010203")).unwrap();
    let new = output(fast.args(["--separator", "ascii"]));
    assert!(
        new.contains("48;2;1;2;3m")
            && new.contains("main *")
            && new.contains("rs 1.99 / node 22.11 / go 1.24")
    );
    assert!(!calls.exists());
    let frame = output(fast.args(["--zsh-frame", "--transient"]));
    assert!(frame.starts_with("1\n%{") && frame.lines().count() == 4);
    assert!(!calls.exists());
}

#[test]
fn project_versions_follow_selectors_binary_and_configured_order() {
    let f = Fixture::new();
    let settings = f.root.join("settings");
    let calls = f.root.join("calls");
    tool_project(&f, SHIM);
    let mut cmd = tool_render(&f);
    let nested = f.repo.join("src/sub");
    fs::create_dir_all(&nested).unwrap();
    cmd.current_dir(&nested);
    let config = "segments=['toolchain']\n[toolchains]\nenabled=true\ndetect=['go','node','rust']\ntimeout_ms=3000";
    fs::write(&settings, config).unwrap();
    let mut fast = tool_render(&f);
    fast.current_dir(&nested).arg("--fast");
    assert!(output(&mut fast).starts_with("1\n"));
    let live = output(&mut cmd);
    assert!(live.starts_with("0\n") && live.contains("go 1.24 · node 22.11 · rs 1.99"));
    assert_eq!(
        fs::read_to_string(&calls).unwrap(),
        "go version\nnode -v\nrustc --version\n"
    );
    fs::remove_file(&calls).unwrap();
    assert_eq!(output(&mut fast), live);
    assert_eq!(output(&mut cmd), live);
    assert!(!calls.exists());
    for pin in ["22", "23"] {
        fs::write(f.repo.join(".nvmrc"), pin).unwrap();
        let miss = output(&mut fast);
        assert!(miss.starts_with("1\n") && !miss.contains("node 22.11"));
        assert_eq!(output(&mut cmd), live);
        assert_eq!(output(&mut fast), live);
    }
    assert!(output(fast.env("RUSTUP_TOOLCHAIN", "beta")).starts_with("1\n"));
    fast.env_remove("RUSTUP_TOOLCHAIN");
    fs::remove_file(f.root.join("node")).unwrap();
    let partial = output(&mut fast);
    assert!(partial.starts_with("0\n") && partial.contains("go 1.24 · rs 1.99"));
    fs::copy(f.root.join("mock-git"), f.root.join("node")).unwrap();
    let partial = output(&mut fast);
    assert!(partial.starts_with("1\n") && partial.contains("go 1.24 · rs 1.99"));
    assert!(output(fast.arg("--no-toolchains")).starts_with("0\n"));
    fs::write(&settings, config.replace("'toolchain'", "'dir'")).unwrap();
    assert!(!output(cmd.arg("--toolchains")).contains("go 1.24"));
}

#[test]
fn tool_detection_stops_at_worktree_or_home_even_without_git_and_dir_segments() {
    let f = Fixture::new();
    tool_project(&f, SHIM);
    let mut cmd = tool_render(&f);
    fs::write(
        f.root.join("settings"),
        "segments=['toolchain']\n[toolchains]\nenabled=true",
    )
    .unwrap();
    for marker in ["Cargo.toml", "package.json", "go.mod"] {
        fs::rename(f.repo.join(marker), f.root.join(marker)).unwrap();
    }
    let home = f.root.join("home");
    let cwd = home.join("project");
    fs::create_dir_all(&cwd).unwrap();
    cmd.arg("--fast").env("HOME", &f.root);
    assert!(output(&mut cmd).starts_with("0\n"));
    cmd.current_dir(&cwd).env("HOME", &home);
    assert!(output(&mut cmd).starts_with("0\n"));
    fs::write(home.join("go.work"), "").unwrap();
    assert!(output(&mut cmd).starts_with("1\n"));
    assert!(!f.root.join("calls").exists());
}

#[test]
fn version_probes_share_a_deadline_and_timeout_never_caches_partial_stdout() {
    let f = Fixture::new();
    tool_project(
        &f,
        r#"
        echo "${0##*/}" >> "$CALLS"
        echo 'rustc 1.99.1'
        exec /bin/sleep 5
    "#,
    );
    fs::write(
        f.root.join("settings"),
        "segments=['toolchain']\n[toolchains]\nenabled=true\ntimeout_ms=200",
    )
    .unwrap();
    let mut cmd = tool_render(&f);
    let start = Instant::now();
    let out = output(&mut cmd);
    assert!(start.elapsed().as_secs_f64() < 1.5);
    assert!(out.starts_with("0\n") && !out.contains("rs 1.99"));
    assert_eq!(fs::read_to_string(f.root.join("calls")).unwrap(), "rustc\n");
    assert!(output(cmd.arg("--fast")).starts_with("1\n"));
}

#[test]
fn refresh_hint_omits_inactive_collectors_and_init_forwards_explicit_flags() {
    let f = Fixture::new();
    for extra in [&[][..], &["--transient"]] {
        let mut c = isolated(BIN, &f.root);
        c.args(["render", "--fast", "--no-time"]).args(extra);
        let plain = output(&mut c);
        assert_eq!(output(c.arg("--with-refresh-hint")), format!("0\n{plain}"));
    }
    for flag in ["--toolchains", "--no-toolchains"] {
        let init = output(isolated(BIN, &f.root).args(["init", "zsh", "--fast", flag]));
        assert!(init.contains(&format!("--zsh-frame --fast {flag}")));
    }
    let gallery = output(isolated(BIN, &f.root).args(["preview", "--toolchains"]));
    assert!(gallery.contains("rs 1.99"));
}

#[test]
fn cache_discovery_respects_empty_overrides_and_reports_unsafe_roots() {
    let f = Fixture::new();
    let mut cmd = isolated(BIN, &f.root);
    cmd.arg("doctor")
        .env("TMPDIR", &f.root)
        .env("AGNOST_CACHE_DIR", "")
        .env("XDG_CACHE_HOME", "");
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    let tmp = f.root.join(format!("agnost-{uid}"));
    assert!(output(&mut cmd).contains(&format!("Cache: {} (secure)", tmp.display())));
    let xdg = f.root.join("xdg");
    assert!(
        output(cmd.env("XDG_CACHE_HOME", &xdg))
            .contains(&format!("Cache: {}/agnost (secure)", xdg.display()))
    );
    let link = f.root.join("link");
    symlink(tmp, &link).unwrap();
    let report = output(cmd.env("AGNOST_CACHE_DIR", &link));
    assert!(report.contains(&format!(
        "Cache: {} (unsafe or unavailable; disabled)",
        link.display()
    )));
}

#[test]
fn cache_entry_and_selector_fifos_cannot_block_fast_render() {
    let f = Fixture::new();
    tool_project(&f, SHIM);
    fs::write(f.root.join("settings"), "git_timeout_ms=3000").unwrap();
    let mut cmd = tool_render(&f);
    assert!(output(&mut cmd).contains("main ±"));
    let cache = f.root.join("cache");
    let path = fs::read_dir(&cache)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(&path).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(&path)
            .arg(f.repo.join(".tool-versions"))
            .status()
            .unwrap()
            .success()
    );
    let out = bounded_output(cmd.args(["--fast", "--toolchains"]));
    assert!(out.status.success() && out.stderr.is_empty());
    let prompt = String::from_utf8(out.stdout).unwrap();
    assert!(prompt.starts_with("1\n") && prompt.contains("main") && !prompt.contains('±'));
}
