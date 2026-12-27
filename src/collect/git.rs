//! Git metadata is always live. Only successfully completed status is cached.
use std::{
    ffi::OsStr,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};

use super::{CollectInput, CollectMode, process::Budget};
use crate::{
    cache::{Directory, Key},
    config::RenderOptions,
    segment::{Segment, SegmentKind, Span},
    theme::GlyphSet,
};

pub(super) struct Repo<'a> {
    pub root: &'a Path,
    dir: PathBuf,
}

fn oid(bytes: &[u8]) -> Option<String> {
    (matches!(bytes.len(), 40 | 64) && bytes.iter().all(u8::is_ascii_hexdigit))
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

fn valid_name(name: &str) -> bool {
    !name.chars().any(|c| c.is_control() || c.is_whitespace())
        && name
            .split('/')
            .all(|s| !s.is_empty() && !s.starts_with('.'))
}

// Absence is a valid unborn branch. Bad or oversized metadata isn't: never
// reuse an ambiguous None == None prediction for an unreadable ref.
fn branch_oid(dir: &Path, common: &Path, name: &str) -> io::Result<Option<String>> {
    let reference = format!("refs/heads/{name}");
    for base in std::iter::once(dir).chain((common != dir).then_some(common)) {
        match read_metadata(&base.join(&reference)) {
            Ok(bytes) => {
                return oid(bytes.trim_ascii_end())
                    .map(Some)
                    .ok_or(io::ErrorKind::InvalidData.into());
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    match read_metadata(&common.join("packed-refs")) {
        Ok(data) => {
            for line in data.split(|&b| b == b'\n') {
                if let Some(value) = line
                    .strip_suffix(reference.as_bytes())
                    .and_then(|p| p.strip_suffix(b" "))
                {
                    return oid(value)
                        .map(Some)
                        .ok_or(io::ErrorKind::InvalidData.into());
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    Ok(None)
}

struct GitSnapshot {
    head_ref: String,
    head_oid: Option<String>,
    status: Status,
    tag: Option<String>,
}

impl GitSnapshot {
    fn current(dir: &Path, common: &Path) -> Option<(Self, bool)> {
        let data = read_metadata(&dir.join("HEAD")).ok()?;
        let head = data.trim_ascii_end();
        let (head_ref, head_oid, cacheable) =
            if let Some(bytes) = head.strip_prefix(b"ref: refs/heads/") {
                let name = String::from_utf8_lossy(bytes);
                if !valid_name(&name) {
                    return None;
                }
                let id = branch_oid(dir, common, &name);
                let cacheable = id.is_ok() && name.as_bytes() == bytes;
                (name.into_owned(), id.ok().flatten(), cacheable)
            } else {
                ("HEAD".to_owned(), Some(oid(head)?), true)
            };
        Some((
            Self {
                head_ref,
                head_oid,
                status: Status::default(),
                tag: None,
            },
            cacheable,
        ))
    }

    fn encode(&self) -> String {
        let s = &self.status;
        format!(
            "{}\n{}\n{}{}{}{}\n{}\n",
            self.head_ref,
            self.head_oid.as_deref().unwrap_or_default(),
            s.ahead as u8,
            s.behind as u8,
            s.dirty as u8,
            s.staged as u8,
            self.tag.as_deref().unwrap_or_default()
        )
    }

    fn apply(&mut self, text: &str) {
        let mut fields = text.split('\n');
        if fields.next() != Some(&self.head_ref)
            || fields.next() != Some(self.head_oid.as_deref().unwrap_or_default())
        {
            return;
        }
        let (Some(bits), Some(tag), Some(""), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return;
        };
        if bits.len() != 4 || !bits.bytes().all(|b| matches!(b, b'0' | b'1')) {
            return;
        }
        if !tag.is_empty() {
            if self.head_ref != "HEAD" || !valid_name(tag) {
                return;
            }
            self.tag = Some(tag.to_owned());
        }
        let flags = bits.as_bytes();
        self.status = Status {
            ahead: flags[0] == b'1',
            behind: flags[1] == b'1',
            dirty: flags[2] == b'1',
            staged: flags[3] == b'1',
        };
    }

    fn probe(&mut self, input: &CollectInput) -> bool {
        let budget = Budget::new(input.git_timeout);
        let command = || {
            let mut cmd = Command::new(&input.git_program);
            cmd.current_dir(&input.cwd).arg("--no-optional-locks");
            cmd
        };
        let untracked = if input.disable_untracked_files_dirty {
            "-uno"
        } else {
            "-unormal"
        };
        let mut status = Status::default();
        if !budget.run(
            command().args(["status", "--porcelain=v2", "--branch", untracked]),
            |line| status.parse(line),
        ) {
            return false;
        }
        self.status = status;
        if self.head_ref == "HEAD" {
            let mut tag = String::new();
            if budget.run(
                command().args(["describe", "--exact-match", "--tags", "HEAD"]),
                |line| tag = String::from_utf8_lossy(line).into_owned(),
            ) && valid_name(&tag)
            {
                self.tag = Some(tag);
            }
        }
        true
    }
}

fn read_metadata(path: &Path) -> io::Result<Vec<u8>> {
    super::read_bounded(path, 1024 * 1024)
}

fn resolve(base: &Path, value: &[u8]) -> Option<PathBuf> {
    let path = value.trim_ascii_end();
    (!path.is_empty()).then(|| base.join(OsStr::from_bytes(path)))
}

pub(super) fn discover(cwd: &Path) -> Option<Repo<'_>> {
    for root in cwd.ancestors() {
        let dot = root.join(".git");
        match fs::metadata(&dot) {
            Ok(meta) if meta.is_dir() => return Some(Repo { root, dir: dot }),
            Ok(_) => {
                return Some(Repo {
                    root,
                    dir: resolve(root, read_metadata(&dot).ok()?.strip_prefix(b"gitdir: ")?)?,
                });
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        }
    }
    None
}

fn hide_status(path: &Path) -> bool {
    let Ok(data) = read_metadata(path) else {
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

pub(super) struct Facts {
    snapshot: GitSnapshot,
    mode: Option<&'static str>,
}

pub(super) fn capture(input: &CollectInput, repo: &Repo<'_>) -> Option<Facts> {
    let dir = &repo.dir;
    let common = match read_metadata(&dir.join("commondir")) {
        Ok(data) => Some(resolve(dir, &data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    let common = common.as_deref().unwrap_or(dir);
    if hide_status(&common.join("config")) || hide_status(&dir.join("config.worktree")) {
        return None;
    }
    let (mut snapshot, cacheable) = GitSnapshot::current(dir, common)?;
    let mode = operation(dir);
    let cache = || {
        if !cacheable {
            return None;
        }
        let key = Key::new(
            "git",
            (
                dir.canonicalize().ok()?,
                input.disable_untracked_files_dirty,
            ),
        );
        Some((Directory::open(&input.cache_dir)?, key))
    };
    match input.mode {
        CollectMode::Fast => {
            if let Some((cache, key)) = cache()
                && let Some(text) = cache.read(&key)
            {
                snapshot.apply(&text);
            }
        }
        CollectMode::Full | CollectMode::Preview => {
            if snapshot.probe(input)
                && input.mode == CollectMode::Full
                && let Some((cache, key)) = cache()
            {
                cache.write(&key, &snapshot.encode());
            }
        }
    }
    Some(Facts { snapshot, mode })
}

pub(super) fn segment(facts: &Facts, opts: &RenderOptions<'_>) -> Option<Segment> {
    let snapshot = &facts.snapshot;
    let status = &snapshot.status;
    let (g, p) = (opts.glyphs, opts.palette);
    let (glyph, name) = if let Some(tag) = snapshot.tag.as_deref() {
        (g.tag, tag)
    } else if snapshot.head_ref == "HEAD" {
        (g.detached, &snapshot.head_oid.as_deref()?[..7])
    } else {
        (g.branch, snapshot.head_ref.as_str())
    };
    let (bg, fg) = if status.dirty || status.staged {
        (p.git_dirty_bg, p.git_dirty_fg)
    } else {
        (p.git_clean_bg, p.git_clean_fg)
    };
    let suffix = status.suffix(g, facts.mode);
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
