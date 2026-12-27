//! Read a usable ref before starting Git. Status and optional tag resolution
//! share one deadline, including stdout draining and waiting for exit.
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawFd, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use super::CollectInput;
use crate::{
    config::RenderOptions,
    segment::{Segment, SegmentKind, Span},
    theme::GlyphSet,
};

enum HeadRef {
    Branch(String),
    Detached(String),
    Tag(String),
}

impl HeadRef {
    fn read(dir: &Path) -> Option<Self> {
        let bytes = metadata_file(&dir.join("HEAD"))?;
        let head = bytes.trim_ascii_end();
        if let Some(name) = head
            .strip_prefix(b"ref: refs/heads/")
            .filter(|s| !s.is_empty())
        {
            Some(Self::Branch(String::from_utf8_lossy(name).into_owned()))
        } else if matches!(head.len(), 40 | 64) && head.iter().all(u8::is_ascii_hexdigit) {
            Some(Self::Detached(
                String::from_utf8_lossy(&head[..7]).into_owned(),
            ))
        } else {
            None
        }
    }
}

// Don't block on a FIFO or allocate arbitrary amounts for a bogus .git file.
fn metadata_file(path: &Path) -> Option<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    file.take(1024 * 1024).read_to_end(&mut data).ok()?;
    Some(data)
}

fn resolve(base: &Path, value: &[u8]) -> Option<PathBuf> {
    let path = value.trim_ascii_end();
    (!path.is_empty()).then(|| base.join(OsStr::from_bytes(path)))
}

fn discover(cwd: &Path) -> Option<PathBuf> {
    for root in cwd.ancestors() {
        let dot = root.join(".git");
        match fs::metadata(&dot) {
            Ok(meta) if meta.is_dir() => return Some(dot),
            Ok(_) => return resolve(root, metadata_file(&dot)?.strip_prefix(b"gitdir: ")?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        }
    }
    None
}

fn hide_status(path: &Path) -> bool {
    let Some(data) = metadata_file(path) else {
        return false;
    };
    let mut in_section = false;
    for line in String::from_utf8_lossy(&data).lines() {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case("[oh-my-zsh]");
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let value = value.trim().trim_matches('"');
            if key.trim().eq_ignore_ascii_case("hide-status")
                && (value == "1" || value.eq_ignore_ascii_case("true"))
            {
                return true;
            }
        }
    }
    false
}

fn hidden(dir: &Path) -> bool {
    let common = metadata_file(&dir.join("commondir")).and_then(|s| resolve(dir, &s));
    hide_status(&common.as_deref().unwrap_or(dir).join("config"))
        || hide_status(&dir.join("config.worktree"))
}

fn operation(dir: &Path) -> Option<&'static str> {
    [
        ("BISECT_LOG", "<B>"),
        ("MERGE_HEAD", ">M<"),
        ("rebase", ">R>"),
        ("rebase-apply", ">R>"),
        ("rebase-merge", ">R>"),
    ]
    .into_iter()
    .find_map(|(file, mode)| fs::exists(dir.join(file)).unwrap_or(false).then_some(mode))
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Status {
    ahead: bool,
    behind: bool,
    dirty: bool,
    staged: bool,
}

impl Status {
    fn parse(&mut self, line: &[u8]) {
        match line {
            [b'1' | b'2', b' ', x, y, ..] => {
                self.staged |= *x != b'.';
                self.dirty |= *y != b'.';
            }
            [b'u', b' ', ..] => {
                self.dirty = true;
                self.staged = true;
            }
            [b'?', b' ', ..] => self.dirty = true,
            _ => {
                if let Some(ab) = line.strip_prefix(b"# branch.ab +") {
                    let mut fields = ab.split(|&b| b == b' ');
                    let positive =
                        |n: &[u8]| n.iter().all(u8::is_ascii_digit) && n.iter().any(|&b| b != b'0');
                    self.ahead = fields.next().is_some_and(positive);
                    self.behind = fields
                        .next()
                        .and_then(|n| n.strip_prefix(b"-"))
                        .is_some_and(positive);
                }
            }
        }
    }

    fn suffix(&self, g: &GlyphSet, mode: Option<&str>) -> String {
        let mut suffix = String::new();
        for (show, glyph) in [
            (self.ahead, g.ahead),
            (self.behind, g.behind),
            (self.dirty, g.dirty),
            (self.staged, g.staged),
        ] {
            if show {
                if suffix.is_empty() {
                    suffix.push(' ');
                }
                suffix.push_str(glyph);
            }
        }
        if let Some(mode) = mode {
            suffix.push(' ');
            suffix.push_str(mode);
        }
        suffix
    }
}

pub(super) fn segment(input: &CollectInput, opts: &RenderOptions<'_>) -> Option<Segment> {
    let dir = discover(&input.cwd)?;
    if hidden(&dir) {
        return None;
    }
    let mut head = HeadRef::read(&dir)?;
    let mode = operation(&dir);
    let mut status = Status::default();
    let untracked = if input.disable_untracked_files_dirty {
        "-uno"
    } else {
        "-unormal"
    };
    let start = Instant::now();
    if !run(
        input,
        start,
        &["status", "--porcelain=v2", "--branch", untracked],
        |line| status.parse(line),
    ) {
        // A timed-out/failed process may already have emitted partial output.
        status = Status::default();
    } else if matches!(head, HeadRef::Detached(_)) {
        let mut tag = String::new();
        if run(
            input,
            start,
            &["describe", "--exact-match", "--tags", "HEAD"],
            |line| {
                tag = String::from_utf8_lossy(line).into_owned();
            },
        ) && !tag.is_empty()
        {
            head = HeadRef::Tag(tag);
        }
    }
    let (g, p) = (opts.glyphs, opts.palette);
    let (glyph, name) = match head {
        HeadRef::Branch(name) => (g.branch, name),
        HeadRef::Tag(name) => (g.tag, name),
        HeadRef::Detached(name) => (g.detached, name),
    };
    let (bg, fg) = if status.dirty || status.staged {
        (p.git_dirty_bg, p.git_dirty_fg)
    } else {
        (p.git_clean_bg, p.git_clean_fg)
    };
    let suffix = status.suffix(g, mode);
    let mut segment = Segment::new(
        SegmentKind::Git,
        bg,
        fg,
        vec![Span::new(format!("{glyph} {name}{suffix}"))],
    );
    if name.chars().nth(20).is_some() {
        let short: String = name.chars().take(16).collect();
        segment.short_spans = Some(vec![Span::new(format!(
            "{glyph} {short}{}{suffix}",
            g.ellipsis
        ))]);
    }
    Some(segment)
}

fn run(input: &CollectInput, start: Instant, args: &[&str], line: impl FnMut(&[u8])) -> bool {
    if start.elapsed() >= input.git_timeout {
        return false;
    }
    let Ok(mut child) = Command::new(&input.git_program)
        .current_dir(&input.cwd)
        .arg("--no-optional-locks")
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    match drain_and_wait(&mut child, start, input.git_timeout, line) {
        Ok(success) => success,
        Err(_) => {
            // SAFETY: process_group(0) created a private group led by this
            // still-unreaped child. Helpers may hold the pipe open too.
            unsafe {
                libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            false
        }
    }
}

fn drain_and_wait(
    child: &mut Child,
    start: Instant,
    timeout: Duration,
    mut line: impl FnMut(&[u8]),
) -> io::Result<bool> {
    let mut stdout = child.stdout.take().unwrap();
    let mut fd = libc::pollfd {
        fd: stdout.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut buf = [0; 16384];
    let mut partial = Vec::new();
    loop {
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        // Only one reader. A read after POLLIN/HUP returns available bytes
        // or EOF; check the deadline even when the writer never pauses.
        let ms = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: fd describes one live, borrowed pipe for the whole call.
        let ready = unsafe { libc::poll(&mut fd, 1, ms) };
        if ready < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if ready == 0 {
            continue;
        }
        let n = stdout.read(&mut buf)?;
        if n == 0 {
            if !partial.is_empty() {
                line(&partial);
            }
            break;
        }
        // Only record prefixes matter for status. Bound memory even for a
        // broken executable writing an endless line without a newline.
        for part in buf[..n].split_inclusive(|&b| b == b'\n') {
            let text = part.strip_suffix(b"\n").unwrap_or(part);
            partial.extend_from_slice(&text[..text.len().min(8192 - partial.len())]);
            if text.len() != part.len() {
                line(&partial);
                partial.clear();
            }
        }
    }
    // EOF alone doesn't mean the child exited: it can close fd 1 and hang.
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(remaining.min(Duration::from_micros(100)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ASCII;

    #[test]
    fn porcelain_records_and_divergence() {
        for (record, expected) in [
            ("1 .M data", " *"),
            ("1 A. data", " +"),
            ("2 R. rename", " +"),
            ("2 RM rename", " *+"),
            ("u UU conflict", " *+"),
            ("? file", " *"),
            ("! ignored", ""),
            ("# branch.ab +0 -0", ""),
            ("# branch.ab +12 -3", " ^v"),
        ] {
            let mut status = Status::default();
            status.parse(record.as_bytes());
            assert_eq!(status.suffix(&ASCII, None), expected);
        }
    }
}
