#![cfg(unix)]

use std::{
    fs,
    hint::black_box,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use agnost::{
    collect::{CollectInput, collect},
    config::{LayoutMode, RenderOptions, ResolvedColorMode, ShellTarget},
    render::render,
    segment::{Segment, SegmentKind},
    theme::{ASCII, POLISH_DARK as P},
};

const OPTS: RenderOptions<'static> = RenderOptions {
    palette: &P,
    glyphs: &ASCII,
    color_mode: ResolvedColorMode::TrueColor,
    shell: ShellTarget::Zsh,
    layout: LayoutMode::TwoLine,
};

struct Fixture {
    root: PathBuf,
    repo: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "agnost-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let repo = root.join("repo");
        let fixture = Self { root, repo };
        git(
            &fixture.root,
            &["init", "--template=", "-b", "main", "repo"],
        );
        fs::write(fixture.repo.join("file"), "hello\n").unwrap();
        git(&fixture.repo, &["add", "file"]);
        git(&fixture.repo, &["commit", "-m", "initial"]);
        fixture
    }

    fn input(&self) -> CollectInput {
        CollectInput {
            cwd: self.repo.clone(),
            home_dir: Some(self.root.clone()),
            git_timeout: Duration::from_secs(3),
            clock: Some("12:34".into()),
            ..Default::default()
        }
    }

    fn script(&self, body: &str) -> PathBuf {
        let path = self.root.join("mock-git");
        fs::write(
            &path,
            format!("#!/bin/sh\n[ \"$1\" = --warmup ] && exit 0\n{body}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        // macOS can spend hundreds of milliseconds on first execution of
        // a new script, before the interpreter even gets to write its PID.
        assert!(
            Command::new(&path)
                .arg("--warmup")
                .status()
                .unwrap()
                .success()
        );
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn git_segment(input: &CollectInput) -> Option<Segment> {
    collect(input, &OPTS)
        .segments
        .into_iter()
        .find(|s| s.kind == SegmentKind::Git)
}

fn check(input: &CollectInput, expected: &str, dirty: bool) -> Segment {
    let s = git_segment(input).unwrap();
    assert_eq!(s.spans[0].text, expected);
    let colors = if dirty {
        (P.git_dirty_bg, P.git_dirty_fg)
    } else {
        (P.git_clean_bg, P.git_clean_fg)
    };
    assert_eq!((s.bg, s.fg), colors);
    s
}

#[test]
fn live_pipeline_preserves_order_plain_spans_and_renderer_escaping() {
    let f = Fixture::new();
    let input = CollectInput {
        cwd: f.repo.join("路径%F"),
        user: "cat".into(),
        hostname: "box.test".into(),
        is_root: true,
        jobs: 1,
        exit_code: 42,
        conda_default_env: Some("ml%".into()),
        duration_ms: Some(3400),
        ..f.input()
    };
    fs::create_dir(&input.cwd).unwrap();
    let state = collect(&input, &OPTS);
    assert!(!state.last_exit_ok);
    use SegmentKind::*;
    assert_eq!(
        state.segments.iter().map(|s| s.kind).collect::<Vec<_>>(),
        [Status, Env, Context, Dir, Git]
    );
    assert_eq!(state.segments[3].spans[0].text, "~/repo/路径%F");
    let prompt = render(
        &state.segments,
        Some(&state.right),
        state.last_exit_ok,
        120,
        &OPTS,
    );
    for part in ["x 42", "ml%%", "@box", "路径%%F", "@ main", "3.4s", "12:34"] {
        assert!(prompt.contains(part), "{prompt}");
    }
    assert!(collect(&f.input(), &OPTS).last_exit_ok);
}

#[test]
fn clean_untracked_unstaged_staged_and_long_unicode_branch() {
    let f = Fixture::new();
    let mut input = f.input();
    check(&input, "@ main", false);
    fs::write(f.repo.join("other.txt"), "x").unwrap();
    check(&input, "@ main *", true);
    input.disable_untracked_files_dirty = true;
    check(&input, "@ main", false);
    fs::write(f.repo.join("file"), "changed").unwrap();
    check(&input, "@ main *", true);
    git(&f.repo, &["add", "file"]);
    check(&input, "@ main +", true);
    fs::write(f.repo.join("file"), "again").unwrap();
    let name = "猫".repeat(21);
    git(&f.repo, &["branch", "-m", &name]);
    let s = check(&input, &format!("@ {name} *+"), true);
    assert_eq!(
        s.short_spans.unwrap()[0].text,
        format!("@ {}... *+", "猫".repeat(16))
    );
}

#[test]
fn upstream_ahead_behind_and_divergence_use_a_local_bare_remote() {
    let f = Fixture::new();
    git(&f.repo, &["commit", "--allow-empty", "-m", "next"]);
    git(&f.root, &["clone", "--bare", "repo", "origin.git"]);
    git(&f.root, &["clone", "origin.git", "client"]);
    let cwd = f.root.join("client");
    let input = CollectInput {
        cwd: cwd.clone(),
        ..f.input()
    };
    git(&cwd, &["commit", "--allow-empty", "-m", "local"]);
    check(&input, "@ main ^", false);
    git(&cwd, &["checkout", "-b", "old", "origin/main~1"]);
    git(&cwd, &["branch", "--set-upstream-to=origin/main"]);
    check(&input, "@ old v", false);
    git(&cwd, &["commit", "--allow-empty", "-m", "fork"]);
    check(&input, "@ old ^v", false);
}

#[test]
fn detached_commit_lightweight_and_packed_annotated_tags() {
    let f = Fixture::new();
    let input = f.input();
    git(&f.repo, &["checkout", "--detach"]);
    let oid = git(&f.repo, &["rev-parse", "HEAD"]);
    check(&input, &format!("# {}", &oid[..7]), false);
    git(&f.repo, &["tag", "light"]);
    check(&input, "tag: light", false);
    let tag = "release-0123456789abcdef";
    git(&f.repo, &["tag", "-a", tag, "-m", "annotated"]);
    git(&f.repo, &["pack-refs", "--all"]);
    fs::write(f.repo.join("file"), "changed").unwrap();
    let s = check(&input, &format!("tag: {tag} *"), true);
    assert_eq!(s.short_spans.unwrap()[0].text, "tag: release-01234567... *");
}

#[test]
fn relative_gitfile_commondir_and_worktree_config_hide_before_spawn() {
    let f = Fixture::new();
    git(&f.repo, &["worktree", "add", "-b", "side", "../linked"]);
    let linked = f.root.join("linked");
    fs::write(
        linked.join(".git"),
        "gitdir: ../repo/.git/worktrees/linked\n",
    )
    .unwrap();
    let mut input = CollectInput {
        cwd: linked.clone(),
        ..f.input()
    };
    fs::write(linked.join("file"), "updated").unwrap();
    check(&input, "@ side *", true);
    input.git_program = f.script("touch \"$(dirname \"$0\")/spawned\"");
    git(&f.repo, &["config", "oh-my-zsh.hide-status", "1"]);
    assert!(git_segment(&input).is_none());
    input.cwd = f.repo.clone();
    assert!(git_segment(&input).is_none());
    git(&f.repo, &["config", "oh-my-zsh.hide-status", "false"]);
    git(&f.repo, &["config", "extensions.worktreeConfig", "true"]);
    git(
        &linked,
        &["config", "--worktree", "oh-my-zsh.hide-status", "true"],
    );
    input.cwd = linked;
    assert!(git_segment(&input).is_none());
    input.cwd = f.root.clone();
    assert!(git_segment(&input).is_none());
    assert!(!f.root.join("spawned").exists());
}

#[test]
fn metadata_survives_missing_or_failed_git_and_mode_precedence() {
    let f = Fixture::new();
    let mut input = f.input();
    input.git_program = f.root.join("missing");
    let dir = f.repo.join(".git");
    for marker in ["rebase-apply", "rebase-merge", "rebase"] {
        fs::create_dir(dir.join(marker)).unwrap();
        check(&input, "@ main >R>", false);
        fs::remove_dir(dir.join(marker)).unwrap();
    }
    fs::write(dir.join("MERGE_HEAD"), "").unwrap();
    check(&input, "@ main >M<", false);
    fs::write(dir.join("BISECT_LOG"), "").unwrap();
    input.git_program = f.script("echo '? partial'; exit 1");
    check(&input, "@ main <B>", false);
    fs::write(dir.join("HEAD"), "a".repeat(64)).unwrap();
    check(&input, "# aaaaaaa <B>", false);
    fs::write(dir.join("HEAD"), "broken").unwrap();
    assert!(git_segment(&input).is_none());
}

#[test]
fn drains_more_than_pipe_capacity_and_checks_status_arguments() {
    let f = Fixture::new();
    let mut input = f.input();
    input.git_program = f.script(
        r#"
        echo "$*" > ../args
        awk 'BEGIN { for (i=0; i<20000; i++) print "? untracked-file"; print "2 R. rename" }'
    "#,
    );
    check(&input, "@ main *+", true);
    assert_eq!(
        fs::read_to_string(f.root.join("args")).unwrap(),
        "--no-optional-locks status --porcelain=v2 --branch -unormal\n"
    );
    input.disable_untracked_files_dirty = true;
    check(&input, "@ main *+", true);
    assert!(
        fs::read_to_string(f.root.join("args"))
            .unwrap()
            .ends_with(" -uno\n")
    );
}

#[test]
fn timeout_reaps_child_discards_partial_status_and_handles_closed_stdout() {
    let f = Fixture::new();
    let mut input = f.input();
    input.git_timeout = Duration::from_millis(100);
    fs::write(f.repo.join(".git/MERGE_HEAD"), "").unwrap();
    for hang in [
        "exec sleep 5",
        "exec 1>&-; exec sleep 5",
        "exec yes '? output'",
        "sleep 5 & exit 0", // a descendant holds the inherited pipe open
    ] {
        input.git_program = f.script(&format!("echo $$ > ../pid; echo '? partial'; {hang}"));
        let start = Instant::now();
        check(&input, "@ main >M<", false);
        let elapsed = start.elapsed();
        assert!(
            elapsed >= input.git_timeout
                && elapsed < input.git_timeout + Duration::from_millis(250),
            "{elapsed:?}"
        );
        let pid = fs::read_to_string(f.root.join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: signal 0 only probes existence. A zombie still has a PID.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
    }
}

#[test]
fn describe_shares_the_status_budget_and_keeps_completed_marks() {
    let f = Fixture::new();
    git(&f.repo, &["checkout", "--detach"]);
    let oid = git(&f.repo, &["rev-parse", "HEAD"]);
    let mut input = f.input();
    input.git_timeout = Duration::from_millis(300);
    input.git_program = f.script(
        r#"
        if [ "$2" = status ]; then sleep 0.18; echo '? changed'; exit 0; fi
        echo wrong-tag; exec sleep 5
    "#,
    );
    let start = Instant::now();
    check(&input, &format!("# {} *", &oid[..7]), true);
    let elapsed = start.elapsed();
    assert!(
        elapsed >= input.git_timeout && elapsed < Duration::from_millis(450),
        "{elapsed:?}"
    );
}

#[test]
#[ignore = "run explicitly with cargo test --release --test collect latency -- --ignored --nocapture"]
fn latency() {
    let f = Fixture::new();
    let slow = f.script("exec sleep 5");
    let measure =
        |label: &str, cwd: &Path, program: &Path, expected: Option<&str>, samples: usize| {
            let mut times = Vec::with_capacity(samples);
            for i in 0..samples + 3 {
                let start = Instant::now();
                let input = CollectInput {
                    cwd: cwd.to_owned(),
                    git_program: program.to_owned(),
                    duration_ms: Some(3400),
                    ..CollectInput::from_process().unwrap()
                };
                let state = collect(&input, &OPTS);
                black_box(render(
                    &state.segments,
                    Some(&state.right),
                    state.last_exit_ok,
                    120,
                    &OPTS,
                ));
                let ms = start.elapsed().as_secs_f64() * 1000.0;
                let git = state.segments.iter().find(|s| s.kind == SegmentKind::Git);
                assert_eq!(git.map(|s| s.spans[0].text.as_str()), expected);
                if program == slow {
                    assert!(ms >= input.git_timeout.as_secs_f64() * 1000.0);
                }
                if i >= 3 {
                    times.push(ms);
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{label}: n={samples} mean={:.3} p50={:.3} p95={:.3} max={:.3} ms",
                times.iter().sum::<f64>() / samples as f64,
                times[(samples - 1) / 2],
                times[(95 * samples).div_ceil(100) - 1],
                times[samples - 1]
            );
        };
    let real = Path::new("git");
    measure("non-git", &f.root, real, None, 200);
    measure("clean", &f.repo, real, Some("@ main"), 100);
    fs::write(f.repo.join("file"), "changed").unwrap();
    measure("dirty", &f.repo, real, Some("@ main *"), 100);
    measure("timeout", &f.repo, &slow, Some("@ main"), 20);
}
