use std::{
    fs::{self, File},
    io::{self, Read, Write},
    mem::MaybeUninit,
    os::unix::{
        fs::{MetadataExt, symlink},
        io::{AsRawFd, FromRawFd},
    },
    process::{Child, Command, Stdio},
    ptr, thread,
    time::{Duration, Instant},
};

use super::{BIN, Fixture, SHIM, failure, isolated, output, tool_project};
use agnost::{
    config::{LayoutMode, SeparatorStyle, ThemeName},
    user_config::UserConfig,
};

fn mode(terminal: &File) -> libc::termios {
    let mut saved = MaybeUninit::uninit();
    // SAFETY: the live slave fd supplies a complete termios on success.
    unsafe {
        assert_eq!(libc::tcgetattr(terminal.as_raw_fd(), saved.as_mut_ptr()), 0);
        saved.assume_init()
    }
}

fn resize(terminal: &File, cols: u16, rows: u16) {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCSWINSZ reads one initialized winsize.
    assert_eq!(
        unsafe { libc::ioctl(terminal.as_raw_fd(), libc::TIOCSWINSZ, &size) },
        0
    );
}

struct Session {
    master: File,
    slave: File,
    original: libc::termios,
    child: Child,
    bytes: Vec<u8>,
}

impl Session {
    fn start(cmd: &mut Command) -> Self {
        let (mut master, mut slave) = (-1, -1);
        // SAFETY: openpty returns two new descriptors; optional pointers are null.
        let (master, slave) = unsafe {
            assert_eq!(
                libc::openpty(
                    &mut master,
                    &mut slave,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut()
                ),
                0
            );
            for fd in [master, slave] {
                assert_eq!(libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC), 0);
            }
            assert_eq!(libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK), 0);
            (File::from_raw_fd(master), File::from_raw_fd(slave))
        };
        resize(&slave, 120, 30);
        let original = mode(&slave);
        let child = cmd
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave.try_clone().unwrap())
            .spawn()
            .unwrap();
        Self {
            master,
            slave,
            original,
            child,
            bytes: Vec::new(),
        }
    }

    fn send(&mut self, keys: &[u8]) {
        self.master.write_all(keys).unwrap();
    }

    fn wait(&mut self, needle: Option<&str>) -> String {
        self.wait_inner(needle, false)
    }

    // Keep the slave open to check restoration. Wait for actual output, not
    // sleeps or EOF, and bound the wait even if the child is stuck in raw mode.
    fn wait_inner(&mut self, needle: Option<&str>, allow_exited: bool) -> String {
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut buf = [0; 8192];
        loop {
            let done = self.child.try_wait().unwrap().is_some();
            match self.master.read(&mut buf) {
                Ok(n) => self.bytes.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let text = String::from_utf8_lossy(&self.bytes);
                    if needle.map_or(done, |s| text.contains(s)) {
                        return String::from_utf8(std::mem::take(&mut self.bytes)).unwrap();
                    }
                    assert!(allow_exited || !done, "exited before {needle:?}: {text:?}");
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("PTY: {e}"),
            }
            assert!(
                Instant::now() < deadline,
                "waiting for {needle:?}: {:?}",
                String::from_utf8_lossy(&self.bytes)
            );
        }
    }

    fn ready(&mut self) -> String {
        let screen = self.wait(Some("\x1b[30;1H"));
        assert!(screen.starts_with("\x1b[?1049h\x1b[?25l"));
        let raw = mode(&self.slave);
        assert_eq!(raw.c_lflag & (libc::ICANON | libc::ECHO | libc::ISIG), 0);
        assert_eq!(raw.c_iflag & libc::IXON, 0);
        assert_eq!(raw.c_cc[libc::VMIN], 0);
        assert_eq!(raw.c_cc[libc::VTIME], 0);
        screen
    }

    fn finish(mut self, keys: &[u8], success: bool) -> String {
        self.send(keys);
        let output = self.wait(None);
        assert_eq!(self.child.wait().unwrap().success(), success, "{output:?}");
        assert!(output.contains("\x1b[0m\x1b[?25h\x1b[?1049l"), "{output:?}");
        // On Darwin restoring ICANON sets the kernel's PENDIN state until
        // the next input. Exercise actual canonical echo before comparing.
        self.send(b"back-in-shell\r");
        self.wait_inner(Some("back-in-shell\r\n"), true);
        let after = mode(&self.slave);
        assert_eq!(after.c_iflag, self.original.c_iflag);
        assert_eq!(after.c_oflag, self.original.c_oflag);
        assert_eq!(after.c_lflag, self.original.c_lflag);
        assert_eq!(after.c_cflag, self.original.c_cflag);
        assert_eq!(after.c_cc, self.original.c_cc);
        output
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const CONFIG: &str = r##"sync=true
color_mode="truecolor"
threshold_ms=1234
git_timeout_ms=3000
segments=["git","env","dir","toolchain"]
[dir]
max_depth=6
truncate_to=2
compact_to=2
[toolchains]
detect=["go","rust"]
timeout_ms=3000
[palette]
dir_bg="#010203"
"##;

#[test]
fn pty_save_arrows_toggles_and_preserve_config() {
    let f = Fixture::new();
    let path = f.root.join("studio.toml");
    fs::write(&path, CONFIG).unwrap();
    let before = fs::metadata(&path).unwrap();
    let mut pty = Session::start(
        isolated(BIN, &f.repo)
            .args(["preview", "-i", "--config"])
            .arg(&path)
            .env("AGNOST_CONFIG", f.root.join("unused")),
    );
    let first = pty.ready();
    assert!(first.contains("overrides: active") && first.contains("\x1b[48;2;1;2;3m"));
    let out = pty.finish(b"\x1b[B\x1b[Ctvm\r", true);
    assert!(out.contains(&format!(
        "\x1b[?1049lSaved configuration to {} (active on next prompt)",
        path.display()
    )));
    let after = fs::metadata(&path).unwrap();
    assert_ne!(before.ino(), after.ino());
    assert_eq!(after.mode() & 0o777, 0o600);
    let mut expected = UserConfig::parse(&path, CONFIG).unwrap();
    expected.theme = ThemeName::Nord;
    expected.separator = SeparatorStyle::Sharp;
    expected.transient = true;
    expected.toolchains.enabled = true;
    expected.layout = LayoutMode::SingleLine;
    assert_eq!(UserConfig::load(Some(&path)).unwrap(), expected);
    let checked = output(
        isolated(BIN, &f.repo)
            .args(["config", "check", "--config"])
            .arg(&path),
    );
    assert_eq!(
        checked,
        format!("Config: {}\n{}", path.display(), expected.to_toml())
    );
    assert!(!f.root.join("unused").exists());
}

#[test]
fn pty_cancel_q_escape_ctrl_c_does_not_touch_config_or_cache() {
    let f = Fixture::new();
    let path = f.root.join("studio.toml");
    fs::write(&path, CONFIG).unwrap();
    let ino = fs::metadata(&path).unwrap().ino();
    for cancel in [b'q', 27, 3] {
        let mut pty = Session::start(
            isolated(BIN, &f.repo)
                .args(["preview", "--interactive"])
                .env("AGNOST_CONFIG", &path),
        );
        pty.ready();
        pty.send(b"\x1b[Bp");
        let next = pty.wait(Some("overrides: off"));
        assert!(next.contains("nord [dark]") && !next.contains("\x1b[48;2;1;2;3m"));
        assert!(!pty.finish(&[cancel], true).contains("Saved"));
        assert_eq!(fs::metadata(&path).unwrap().ino(), ino);
        assert_eq!(fs::read_to_string(&path).unwrap(), CONFIG);
        assert!(!f.root.join("cache").exists());
    }
}

#[test]
fn pty_resize_reflows_without_keys_or_reprobing() {
    let f = Fixture::new();
    tool_project(&f, SHIM);
    let calls = f.root.join("calls");
    let path = f.root.join("studio.toml");
    fs::write(&path, "git_timeout_ms=3000\n[toolchains]\ntimeout_ms=3000").unwrap();
    let mut pty = Session::start(
        isolated(BIN, &f.repo)
            .args(["preview", "-i"])
            .env("COLUMNS", "77")
            .env("CONDA_DEFAULT_ENV", "base")
            .env("AGNOST_CONFIG", &path)
            .env("HOME", &f.root)
            .env("PATH", &f.root)
            .env("AGNOST_GIT_BIN", f.root.join("mock-git"))
            .env("CALLS", &calls),
    );
    let first = pty.ready();
    assert!(first.contains("cols: 120") && first.contains("~/repo") && first.contains("main ±"));
    assert!(first.contains("~/projects/agnost") && first.contains("22:45"));
    let probes = fs::read_to_string(&calls).unwrap();
    assert_eq!(probes.lines().count(), 4, "{probes}");
    pty.send(b"vhhbc");
    let next = pty.wait(Some("node 22.11"));
    let live = next.split("Scenario Showcase").next().unwrap();
    assert!(live.contains("rs 1.99 · node 22.11 · go 1.24") && live.contains(""));
    assert!(!live.contains("mbase ") && !next.contains("22:45"));
    pty.send(b"r");
    pty.wait(Some("22:45"));
    resize(&pty.slave, 34, 24);
    let narrow = pty.wait(Some("\x1b[24;1H"));
    assert!(
        narrow.contains("cols: 34") && narrow.contains("…/agnost"),
        "{narrow:?}"
    );
    assert!(!narrow.contains("~/projects/agnost"));
    resize(&pty.slave, 112, 28);
    let wide = pty.wait(Some("\x1b[28;1H"));
    assert!(wide.contains("cols: 112") && wide.contains("~/projects/agnost"));
    resize(&pty.slave, 112, 32);
    pty.wait(Some("\x1b[32;1H"));
    pty.finish(b"q", true);
    assert_eq!(fs::read_to_string(calls).unwrap(), probes);
    assert!(!f.root.join("cache").exists());
}

#[test]
fn pty_new_path_cli_overrides_reset_and_clear_palette() {
    let f = Fixture::new();
    let path = f.root.join("xdg/agnost/config.toml");
    let run = || {
        let mut cmd = isolated(BIN, &f.root);
        cmd.args([
            "preview",
            "-i",
            "--theme",
            "gruvbox-dark",
            "--cols",
            "90",
            "--single-line",
            "--no-time",
        ])
        .env("AGNOST_THEME", "nord")
        .env("XDG_CONFIG_HOME", f.root.join("xdg"));
        Session::start(&mut cmd)
    };
    let mut pty = run();
    let first = pty.ready();
    assert!(first.contains("gruvbox [dark]") && first.contains("cols: 90"));
    assert!(!path.parent().unwrap().exists());
    pty.finish(b"jcmrs", true);
    let config = UserConfig::load(Some(&path)).unwrap();
    assert_eq!(config.theme, ThemeName::Gruvbox);
    assert_eq!(config.layout, LayoutMode::SingleLine);
    assert!(!config.show_time);
    fs::write(&path, CONFIG).unwrap();
    let mut pty = run();
    pty.ready();
    pty.finish(b"pjs", true);
    let config = UserConfig::load(Some(&path)).unwrap();
    assert_eq!(config.theme, ThemeName::CatppuccinLatte);
    assert_eq!(config.palette, Default::default());
}

#[test]
fn pty_save_rechecks_symlink_and_cleans_up_failed_write() {
    let f = Fixture::new();
    let path = f.root.join("new/settings");
    let mut pty = Session::start(
        isolated(BIN, &f.root)
            .args(["preview", "-i", "--config"])
            .arg(&path),
    );
    pty.ready();
    assert!(!path.parent().unwrap().exists());
    fs::create_dir(path.parent().unwrap()).unwrap();
    let victim = f.root.join("victim");
    fs::write(&victim, CONFIG).unwrap();
    symlink(&victim, &path).unwrap();
    let result = pty.finish(b"s", false);
    assert!(
        result.contains("symlink") && !result.contains("Saved"),
        "{result:?}"
    );
    assert!(path.is_symlink());
    assert_eq!(fs::read_to_string(victim).unwrap(), CONFIG);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    assert!(UserConfig::load_for_edit(Some(&path)).is_err());
}

#[test]
fn piped_preview_fails_before_terminal_setup() {
    let mut cmd = isolated(BIN, std::path::Path::new("/"));
    cmd.args(["preview", "-i"]).stdin(Stdio::piped());
    assert_eq!(
        failure(&mut cmd),
        "agnost: interactive preview requires a TTY\n"
    );
}
