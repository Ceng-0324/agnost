use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

pub const UTF8_LOCALE: &str = if cfg!(target_os = "macos") {
    "en_US.UTF-8"
} else {
    "C.UTF-8"
};

pub struct Fixture {
    pub root: PathBuf,
    pub repo: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "agnost-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        // Match current_dir() even when TMPDIR goes through /var -> /private/var.
        let root = root.canonicalize().unwrap();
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

    pub fn script(&self, body: &str) -> PathBuf {
        self.script_at("mock-git", body)
    }

    pub fn script_at(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::write(
            &path,
            format!("#!/bin/sh\n[ \"$1\" = --warmup ] && exit 0\n{body}\n"),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        // macOS can spend hundreds of milliseconds on first execution of a new
        // script; Linux multithreaded fork/exec can briefly report ETXTBSY while
        // a sibling test thread's forked child has not yet called execve.
        let mut attempts = 0;
        let status = loop {
            match Command::new(&path).arg("--warmup").status() {
                Ok(status) => break status,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 100 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Err(e) => panic!("warmup {}: {e}", path.display()),
            }
        };
        assert!(status.success());
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env("LANG", UTF8_LOCALE)
        .env("LC_ALL", UTF8_LOCALE)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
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
