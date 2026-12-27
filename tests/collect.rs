#![cfg(unix)]

use std::{
    fs,
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};

use agnost::{
    collect::{CollectInput, CollectMode, collect},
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

mod support;
use support::{Fixture, git};

impl Fixture {
    fn input(&self) -> CollectInput {
        CollectInput {
            cwd: self.repo.clone(),
            cache_dir: self.root.join("cache"),
            home_dir: Some(self.root.clone()),
            git_timeout: Duration::from_secs(3),
            clock: Some("12:34".into()),
            ..Default::default()
        }
    }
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
            for mode in [CollectMode::Full, CollectMode::Fast] {
                if program == slow && mode == CollectMode::Fast {
                    continue;
                }
                let mut times = Vec::with_capacity(samples);
                for i in 0..samples + 3 {
                    let start = Instant::now();
                    let input = CollectInput {
                        mode,
                        cache_dir: f.root.join("cache"),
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
                    "{mode:?} {label}: n={samples} mean={:.3} p50={:.3} p95={:.3} max={:.3} ms",
                    times.iter().sum::<f64>() / samples as f64,
                    times[(samples - 1) / 2],
                    times[(95 * samples).div_ceil(100) - 1],
                    times[samples - 1]
                );
            }
        };
    let real = Path::new("git");
    measure("non-git", &f.root, real, None, 200);
    measure("clean", &f.repo, real, Some("@ main"), 100);
    fs::write(f.repo.join("file"), "changed").unwrap();
    measure("dirty", &f.repo, real, Some("@ main *"), 100);
    measure("timeout", &f.repo, &slow, Some("@ main"), 20);
}

#[test]
fn fast_invalidates_loose_and_packed_commits_and_same_oid_switches() {
    let f = Fixture::new();
    let full = f.input();
    let fast = CollectInput {
        mode: CollectMode::Fast,
        git_program: f.script(": > ../spawned"),
        ..full.clone()
    };
    assert!(!collect(&full, &OPTS).needs_refresh);
    assert!(collect(&fast, &OPTS).needs_refresh);
    for packed in [false, true] {
        fs::write(f.repo.join("file"), format!("changed {packed}")).unwrap();
        check(&full, "@ main *", true);
        if packed {
            git(&f.repo, &["pack-refs", "--all", "--prune"]);
        }
        check(&fast, "@ main *", true);
        git(&f.repo, &["commit", "-am", "advance"]);
        if packed {
            git(&f.repo, &["pack-refs", "--all", "--prune"]);
        }
        check(&fast, "@ main", false);
    }
    fs::write(f.repo.join("file"), "again").unwrap();
    check(&full, "@ main *", true);
    git(&f.repo, &["switch", "-c", "topic/side"]);
    check(&fast, "@ topic/side", false);
    git(&f.repo, &["config", "oh-my-zsh.hide-status", "true"]);
    assert!(!collect(&fast, &OPTS).needs_refresh);
    assert!(git_segment(&fast).is_none());
    assert!(!f.root.join("spawned").exists());
}

#[test]
fn fast_handles_unborn_worktree_and_detached_tag_with_live_operations() {
    let f = Fixture::new();
    git(&f.repo, &["worktree", "add", "-b", "side", "../linked"]);
    let mut input = CollectInput {
        cwd: f.root.join("linked"),
        ..f.input()
    };
    fs::write(input.cwd.join("file"), "dirty").unwrap();
    check(&input, "@ side *", true);
    input.mode = CollectMode::Fast;
    git(&f.repo, &["pack-refs", "--all", "--prune"]);
    check(&input, "@ side *", true);
    git(&input.cwd, &["commit", "-am", "next"]);
    check(&input, "@ side", false);
    git(&f.repo, &["checkout", "--detach"]);
    git(&f.repo, &["tag", "release"]);
    input = f.input();
    check(&input, "tag: release", false);
    input.mode = CollectMode::Fast;
    fs::write(f.repo.join(".git/MERGE_HEAD"), "").unwrap();
    check(&input, "tag: release >M<", false);
    fs::write(f.repo.join(".git/HEAD"), "a".repeat(64)).unwrap();
    check(&input, "# aaaaaaa >M<", false);
    git(&f.root, &["init", "--template=", "-b", "fresh", "empty"]);
    input.cwd = f.root.join("empty");
    fs::write(input.cwd.join("new"), "x").unwrap();
    input.mode = CollectMode::Full;
    check(&input, "@ fresh *", true);
    input.mode = CollectMode::Fast;
    check(&input, "@ fresh *", true);
}

#[test]
fn failed_and_timed_out_status_never_replace_a_good_snapshot() {
    let f = Fixture::new();
    let mut full = f.input();
    full.git_program = f.script("echo '# branch.ab +2 -3'; echo '1 MM file'");
    check(&full, "@ main ^v*+", true);
    let fast = CollectInput {
        mode: CollectMode::Fast,
        ..full.clone()
    };
    full.git_timeout = Duration::from_millis(100);
    for action in ["exit 1", "exec sleep 5"] {
        full.git_program = f.script(&format!("echo '? partial'; {action}"));
        check(&full, "@ main", false);
        check(&fast, "@ main ^v*+", true);
    }
}

#[test]
fn insecure_directory_corrupt_or_symlinked_snapshot_degrades_to_miss() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let f = Fixture::new();
    let mut full = f.input();
    let cache = full.cache_dir.clone();
    fs::write(f.repo.join("file"), "changed").unwrap();
    check(&full, "@ main *", true);
    let fast = CollectInput {
        mode: CollectMode::Fast,
        ..full.clone()
    };
    let file = fs::read_dir(&cache)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        cache.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let good = fs::read_to_string(&file).unwrap();
    assert!(!good.contains('\x1b'));
    fs::write(f.repo.join("file"), "hello\n").unwrap();
    for mode in [0o777, 0o720, 0o702] {
        fs::set_permissions(&cache, fs::Permissions::from_mode(mode)).unwrap();
        check(&fast, "@ main", false);
        check(&full, "@ main", false);
        assert_eq!(fs::read_to_string(&file).unwrap(), good);
    }
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
    let link = f.root.join("link");
    symlink(&cache, &link).unwrap();
    for path in [&link, &link.join(""), &link.join(".")] {
        assert!(!agnost::cache::is_secure(path), "{}", path.display());
    }
    full.cache_dir = link;
    check(&full, "@ main", false);
    full.mode = CollectMode::Fast;
    check(&full, "@ main", false);
    check(&fast, "@ main *", true);
    for bad in [
        vec![0xff],
        good.replacen("agnost-v1", "agnost-v2", 1).into_bytes(),
        good.replace("0010\n", "101x\n").into_bytes(),
        vec![b'x'; 16385],
    ] {
        fs::write(&file, bad).unwrap();
        check(&fast, "@ main", false);
    }
    let target = f.root.join("target");
    fs::write(&target, &good).unwrap();
    fs::remove_file(&file).unwrap();
    symlink(&target, &file).unwrap();
    check(&fast, "@ main", false);
    check(&f.input(), "@ main", false);
    assert_eq!(fs::read_to_string(target).unwrap(), good);
    assert!(!file.is_symlink());
}
