//! Resolve shims without invoking them. Execute the PATH spelling, not the
//! canonical target: multicall binaries (notably rustup) dispatch on argv[0].
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use super::{CollectInput, CollectMode, process::Budget};
use crate::{
    cache::{Directory, Key},
    config::RenderOptions,
    segment::{Segment, SegmentKind, Span},
    user_config::Toolchain,
};

const SELECTORS: &[&str] = &[
    "rust-toolchain.toml",
    "rust-toolchain",
    ".nvmrc",
    ".node-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
];
const OVERRIDES: &[&str] = &[
    "RUSTUP_TOOLCHAIN",
    "NODE_VERSION",
    "NVM_BIN",
    "GOROOT",
    "ASDF_RUST_VERSION",
    "ASDF_NODEJS_VERSION",
    "ASDF_GOLANG_VERSION",
    "MISE_RUST_VERSION",
    "MISE_NODE_VERSION",
    "MISE_GO_VERSION",
];

fn fingerprint(dirs: &[&Path]) -> io::Result<u64> {
    let mut hash = DefaultHasher::new();
    for key in OVERRIDES {
        env::var_os(key).hash(&mut hash);
    }
    for dir in dirs {
        for selector in SELECTORS {
            let path = dir.join(selector);
            let bytes = match super::read_bounded(&path, 16 * 1024) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            path.hash(&mut hash);
            bytes.hash(&mut hash);
        }
    }
    Ok(hash.finish())
}

fn binary(cwd: &Path, name: &str) -> Option<(PathBuf, fs::Metadata)> {
    env::split_paths(&env::var_os("PATH")?).find_map(|dir| {
        let path = cwd.join(dir).join(name);
        let meta = path.metadata().ok()?;
        (meta.is_file() && meta.mode() & 0o111 != 0).then_some((path, meta))
    })
}

fn version(tool: Toolchain, line: &[u8]) -> Option<String> {
    let prefix = match tool {
        Toolchain::Rust => "rustc ",
        Toolchain::Node => "v",
        Toolchain::Go => "go version go",
    };
    let raw = std::str::from_utf8(line)
        .ok()?
        .strip_prefix(prefix)?
        .split_ascii_whitespace()
        .next()?;
    let (major, rest) = raw.split_once('.')?;
    let minor = rest.split(['.', '-']).next()?;
    let short = format!("{major}.{minor}");
    valid_version(&short).then_some(short)
}

fn valid_version(value: &str) -> bool {
    let numeric = |s: &str| (1..=6).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    value
        .split_once('.')
        .is_some_and(|(a, b)| numeric(a) && numeric(b))
}

pub(super) fn capture(input: &CollectInput, root: Option<&Path>) -> (Vec<String>, bool) {
    let mut dirs = Vec::new();
    // current_dir is physical; HOME may use a symlink (e.g. /var on macOS).
    let home = input.home_dir.as_deref().map(|p| {
        if input.cwd.starts_with(p) {
            p.to_path_buf()
        } else {
            p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
        }
    });
    for dir in input.cwd.ancestors() {
        dirs.push(dir);
        if Some(dir) == root || Some(dir) == home.as_deref() {
            break;
        }
    }
    let mut labels = Vec::new();
    let mut pending = false;
    let selectors = std::cell::LazyCell::new(|| {
        if input.mode == CollectMode::Preview {
            None
        } else {
            fingerprint(&dirs).ok()
        }
    });
    let cache = std::cell::LazyCell::new(|| Directory::open(&input.cache_dir));
    let budget = std::cell::LazyCell::new(|| {
        Budget::new(Duration::from_millis(input.toolchains.timeout_ms))
    });
    for &tool in &input.toolchains.detect {
        let (markers, program, arg): (&[&str], _, _) = match tool {
            Toolchain::Rust => (
                &["Cargo.toml", "rust-toolchain.toml", "rust-toolchain"],
                "rustc",
                "--version",
            ),
            Toolchain::Node => (&["package.json", ".nvmrc", ".node-version"], "node", "-v"),
            Toolchain::Go => (&["go.mod", "go.work"], "go", "version"),
        };
        if !dirs
            .iter()
            .any(|d| markers.iter().any(|m| d.join(m).is_file()))
        {
            continue;
        }
        let Some((path, meta)) = binary(&input.cwd, program) else {
            continue;
        };
        let entry = selectors.and_then(|selector| {
            let key = Key::new(
                program,
                (
                    &path,
                    path.canonicalize().ok(),
                    meta.mtime(),
                    meta.mtime_nsec(),
                    meta.size(),
                    selector,
                ),
            );
            Some((cache.as_ref()?, key))
        });
        let cached = entry
            .as_ref()
            .and_then(|(cache, key)| cache.read(key))
            .filter(|v| valid_version(v));
        let value = if let Some(v) = cached {
            v
        } else if input.mode == CollectMode::Fast {
            pending = true;
            continue;
        } else {
            let mut found = None;
            if !budget.run(
                Command::new(&path).current_dir(&input.cwd).arg(arg),
                |line| {
                    if found.is_none() {
                        found = version(tool, line);
                    }
                },
            ) {
                continue;
            }
            let Some(value) = found else {
                continue;
            };
            if let Some((cache, key)) = entry {
                cache.write(&key, &value);
            }
            value
        };
        labels.push(format!("{} {value}", tool.label()));
    }
    (labels, pending)
}

pub(super) fn segment(labels: &[String], opts: &RenderOptions<'_>) -> Option<Segment> {
    (!labels.is_empty()).then(|| {
        Segment::new(
            SegmentKind::Toolchain,
            opts.palette.toolchain_bg,
            opts.palette.toolchain_fg,
            vec![Span::new(labels.join(if opts.glyphs.divider.is_ascii() {
                " / "
            } else {
                " · "
            }))],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_only_two_numeric_components() {
        assert_eq!(
            version(Toolchain::Rust, b"rustc 1.99.1-nightly (123)").as_deref(),
            Some("1.99")
        );
        assert_eq!(
            version(Toolchain::Node, b"v22.11.0").as_deref(),
            Some("22.11")
        );
        assert_eq!(
            version(Toolchain::Go, b"go version go1.24.2 darwin/arm64").as_deref(),
            Some("1.24")
        );
        for bad in [
            "v1",
            "v.1",
            "1.2",
            "v1.\x1b[1m",
            "v1.2%F",
            "v1-2",
            "vfoo.bar",
        ] {
            assert!(version(Toolchain::Node, bad.as_bytes()).is_none());
        }
    }
}
