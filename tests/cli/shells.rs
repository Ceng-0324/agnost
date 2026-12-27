use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use super::{BIN, Fixture, git, isolated, output, zsh};

fn on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH").unwrap())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

// Always include the system shell (Apple's Bash 3.2), even with Homebrew first.
fn bashes() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("/bin/bash")];
    if let Some(path) = on_path("bash")
        && path.canonicalize().unwrap() != paths[0].canonicalize().unwrap()
    {
        paths.push(path);
    }
    paths
}

fn bash(path: &Path, cwd: &Path) -> Command {
    let mut c = isolated(path.to_str().unwrap(), cwd);
    c.args(["--noprofile", "--norc"]).env("AGNOST", BIN);
    c
}

#[test]
fn bash_pty_readline_injection_hooks_timer_jobs_and_reload() {
    let f = Fixture::new();
    let dir = r"$(touch PWN) `touch TICK` $HOME \u \w \n 100%";
    let branch = "topic-$(>BRANCH)-`>REF`-$HOME-100%";
    git(&f.repo, &["branch", "-m", branch]);
    let cwd = f.repo.join(dir);
    fs::create_dir(&cwd).unwrap();
    fs::write(f.root.join("test bashrc"), r#"
        # zpty starts with echo off, which also disables Readline editing.
        stty echo cols 300 rows 30
        shopt -u promptvars
        COLUMNS=300
        hook() { printf 'hook:%s\n' "$?"; }
        if (( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 1) )); then
          PROMPT_COMMAND=(hook 'echo tail-hook')
        else
          PROMPT_COMMAND='hook; echo tail-hook'
        fi
        init=$("$AGNOST" init bash --config "$HOME/config.toml" --fast --no-time --threshold-ms 100 --transient)
        eval "$init"
        eval "$init"
        eval "$("$AGNOST" completions bash)"
        agnost() { printf 'args: %s\n' "$*"; }
    "#).unwrap();
    for bin in bashes() {
        fs::write(f.root.join("config.toml"), "transient=true").unwrap();
        output(
            zsh(&cwd)
                .env("HOME", &f.root)
                .env("BASH_BIN", &bin)
                .env("CONDA_DEFAULT_ENV", "$(touch ENV)")
                .env("DIR_LITERAL", dir)
                .env("REF_LITERAL", branch)
                .env("BASH_SILENCE_DEPRECATION_WARNING", "1")
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bash-pty.zsh")),
        );
        for marker in ["PWN", "TICK", "BRANCH", "REF", "ENV"] {
            assert!(!cwd.join(marker).exists(), "executed {marker}");
        }
    }
}

#[test]
fn bash_subprocess_quotes_paths_and_forwards_overrides_and_status() {
    let f = Fixture::new();
    let exe = f.root.join("agnost's $(touch BAD) binary");
    fs::copy(BIN, &exe).unwrap();
    let config = "cfg's `touch BAD` file";
    fs::write(f.root.join(config), "theme='solarized'\ntransient=true").unwrap();
    for bin in bashes() {
        let out = output(bash(&bin, &f.root).env("AGNOST", &exe).env("CFG", config)
            .env("CONDA_DEFAULT_ENV", "base").env("PATH", "/usr/bin:/bin").args(["-c", r#"
            set -u
            PROMPT_COMMAND='printf "saved:%s\n" "$?"'
            init=$("$AGNOST" init bash --config "$CFG" --theme nord --color-mode ansi256 --separator ascii --single-line --fast --no-time --no-conda-base --no-toolchains --threshold-ms 10 --git-timeout-ms 0 --transient)
            eval "$init"; eval "$init"
            cd repo
            echo "$AGNOST_GIT_BIN"
            echo "$CONDA_CHANGEPS1:$VIRTUAL_ENV_DISABLE_PROMPT"
            (exit 127); eval "$PROMPT_COMMAND"
            [[ $PS1 == '$_AGNOST_PS1' ]] || exit 2
            printf '%s' "$_AGNOST_PS1"
        "#]));
        let selected = out.lines().next().unwrap();
        assert!(!selected.is_empty());
        if cfg!(target_os = "macos") {
            assert_ne!(selected, "/usr/bin/git");
        }
        assert_eq!(out.lines().count(), 4, "{out:?}");
        assert!(
            out.contains("false:1\nsaved:127\n") && out.contains("x 127") && out.contains("@ main"),
            "{out:?}"
        );
        assert!(
            !out.contains("base") && out.ends_with("\x01\x1b[38;5;131m\x02>\x01\x1b[0m\x02 "),
            "{out:?}"
        );
        assert!(!f.root.join("BAD").exists() && !f.repo.join("BAD").exists());
    }
}

#[test]
fn fish_quotes_paths_and_consumes_preexec_duration_once() {
    let f = Fixture::new();
    let exe = f.root.join("agnost's (touch BAD) binary");
    fs::copy(BIN, &exe).unwrap();
    let config = r"cfg's \\ (touch BAD) file";
    fs::write(
        f.root.join(config),
        "theme='nord'\ntransient=true\nthreshold_ms=100\nseparator='sharp'",
    )
    .unwrap();
    let script = output(isolated(exe.to_str().unwrap(), &f.root).args([
        "init",
        "fish",
        "--config",
        config,
        "--no-time",
        "--transient",
        "--fast",
        "--toolchains",
    ]));
    for part in [
        r"agnost\'s (touch BAD) binary'",
        r"cfg\'s \\\\ (touch BAD) file'",
        "set -gx CONDA_CHANGEPS1 false",
        "set -gx VIRTUAL_ENV_DISABLE_PROMPT 1",
        "command -s git",
        "--on-event fish_preexec",
        "function fish_prompt\n    set -l exit_code $status",
        "set -e -g _AGNOST_PENDING",
        "--duration-ms \"$CMD_DURATION\"",
        "count (jobs -p)",
        "render --shell fish",
        "--fast --toolchains --no-time",
        "function fish_right_prompt\nend",
    ] {
        assert!(script.contains(part), "{part}: {script}");
    }
    assert!(!script.contains("--transient"));
    let Some(fish) = on_path("fish") else { return };
    fs::write(f.root.join("init.fish"), script).unwrap();
    let out = output(isolated(fish.to_str().unwrap(), &f.root).args([
        "-N",
        "-c",
        r#"
        source init.fish; source init.fish
        cd repo
        echo "$CONDA_CHANGEPS1:$VIRTUAL_ENV_DISABLE_PROMPT"
        sleep 0.4 &
        false; fish_prompt
        true; fish_prompt
        fish_right_prompt
        wait
    "#,
    ]));
    assert!(
        out.starts_with("false:1\n") && out.contains("✘ 1") && out.contains("\x1b[48;5;67m"),
        "{out:?}"
    );
    assert!(out.contains("⚙"), "{out:?}");
    assert_eq!(out.matches("╭─").count(), 2);
    output(
        zsh(&f.root)
            .env("FISH_BIN", &fish)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fish-pty.zsh")),
    );
    assert!(!f.root.join("BAD").exists() && !f.repo.join("BAD").exists());
}

#[test]
fn completions_load_and_offer_contextual_candidates_in_live_shells() {
    let f = Fixture::new();
    for shell in ["bash", "zsh", "fish"] {
        let script = output(
            isolated(BIN, &f.root)
                .env("AGNOST_CONFIG", "missing")
                .args(["completions", shell]),
        );
        assert!(!script.contains("zsh-frame"));
        fs::write(f.root.join(format!("comp.{shell}")), script).unwrap();
    }
    fs::write(f.root.join("config.toml"), "").unwrap();
    fs::write(f.root.join("two words.toml"), "").unwrap();
    for bin in bashes() {
        output(bash(&bin, &f.root).args(["-n", "comp.bash"]));
        let out = output(bash(&bin, &f.root).args([
            "-c",
            r#"
            source comp.bash
            complete -p agnost
            check() {
                COMP_WORDS=(agnost "$@")
                COMP_CWORD=$((${#COMP_WORDS[@]} - 1))
                _agnost_completions
                printf '<%s>' "${COMPREPLY[@]}"; echo
            }
            check --config init init bash --theme ''
            check render --shell f
            check config ch
            check preview -i --theme=tok
            check completions b
            check init fish --config two
        "#,
        ]));
        assert!(
            out.contains("-F _agnost_completions agnost")
                && out.contains("<tokyo-night>")
                && out.contains("<catppuccin-latte>"),
            "{out:?}"
        );
        assert!(
            out.ends_with("<fish>\n<check>\n<--theme=tokyo-night>\n<bash>\n<two words.toml>\n"),
            "{out:?}"
        );
    }
    output(zsh(&f.root).args(["-n", "comp.zsh"]));
    fs::write(
        f.root.join(".zshrc"),
        r#"
        autoload -Uz compinit; compinit -i -D
        source comp.zsh
        agnost() { print -r -- "args: $*" }
    "#,
    )
    .unwrap();
    output(zsh(&f.root).arg(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/completion-pty.zsh"
    )));
    if let Some(fish) = on_path("fish") {
        let out = output(isolated(fish.to_str().unwrap(), &f.root).args([
            "-N",
            "-c",
            r#"
            source comp.fish
            complete -C 'agnost --config init init bash --theme tok'
            complete -C 'agnost config ch'
            complete -C 'agnost preview --config confi'
        "#,
        ]));
        assert_eq!(out, "tokyo-night\ncheck\nconfig.toml\n");
    }
}
