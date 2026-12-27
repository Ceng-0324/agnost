//! Private, bounded snapshots. Pin the checked directory for all entry operations:
//! even replacing its path between validation and rename cannot redirect a write.
use std::{
    env,
    ffi::{CStr, CString},
    fs::{self, DirBuilder, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
        io::{AsRawFd, FromRawFd},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const HEADER: &str = "agnost-v1\n";
const LIMIT: u64 = 16 * 1024;

fn uid() -> u32 {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

pub fn root() -> PathBuf {
    let path = |k| env::var_os(k).filter(|s| !s.is_empty()).map(PathBuf::from);
    path("AGNOST_CACHE_DIR")
        .or_else(|| path("XDG_CACHE_HOME").map(|p| p.join("agnost")))
        .unwrap_or_else(|| {
            path("TMPDIR")
                .unwrap_or_else(|| "/tmp".into())
                .join(format!("agnost-{}", uid()))
        })
}

/// Check (and if missing, create) the directory using the collectors' rules.
pub fn is_secure(root: &Path) -> bool {
    Directory::open(root).is_some()
}

pub(crate) struct Directory(File);

impl Directory {
    pub(crate) fn open(root: &Path) -> Option<Self> {
        // A trailing slash or /. otherwise forces the kernel to follow the
        // final symlink even with lstat/O_NOFOLLOW.
        let root = root.components().as_path();
        let meta = match fs::symlink_metadata(root) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(root)
                    .ok()?;
                fs::symlink_metadata(root).ok()?
            }
            Err(_) => return None,
        };
        let trusted = |m: &fs::Metadata| m.is_dir() && m.uid() == uid() && m.mode() & 0o022 == 0;
        if !trusted(&meta) {
            return None;
        }
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root)
            .ok()?;
        let actual = dir.metadata().ok()?;
        (trusted(&actual) && (actual.dev(), actual.ino()) == (meta.dev(), meta.ino()))
            .then_some(Self(dir))
    }

    fn file(&self, name: &CStr, flags: i32) -> Option<File> {
        // C variadics keep Linux's unsigned mode_t but promote Darwin's u16 to int.
        #[cfg(target_os = "linux")]
        let mode: libc::mode_t = 0o600;
        #[cfg(not(target_os = "linux"))]
        let mode: libc::c_int = 0o600;
        // SAFETY: live directory fd, generated single-component C string.
        let fd = unsafe {
            libc::openat(
                self.0.as_raw_fd(),
                name.as_ptr(),
                flags | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY,
                mode,
            )
        };
        // SAFETY: openat returned a new descriptor if nonnegative.
        (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) })
    }

    pub(crate) fn read(&self, key: &Key) -> Option<String> {
        let file = self.file(&key.0, libc::O_RDONLY)?;
        let m = file.metadata().ok()?;
        if !m.is_file() || m.uid() != uid() || m.mode() & 0o022 != 0 || m.len() > LIMIT {
            return None;
        }
        let mut text = String::with_capacity(m.len() as usize);
        file.take(LIMIT).read_to_string(&mut text).ok()?;
        if text.len() as u64 != m.len() || !text.starts_with(HEADER) {
            return None;
        }
        text.drain(..HEADER.len());
        Some(text)
    }

    pub(crate) fn write(&self, key: &Key, body: &str) {
        if body.len() as u64 > LIMIT - HEADER.len() as u64 {
            return;
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = CString::new(format!(
            ".tmp-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
        .unwrap();
        let Some(mut file) = self.file(&temp, libc::O_CREAT | libc::O_EXCL | libc::O_WRONLY) else {
            return;
        };
        let fd = self.0.as_raw_fd();
        let written = file
            .write_all(HEADER.as_bytes())
            .and_then(|_| file.write_all(body.as_bytes()));
        // SAFETY: both names and the pinned directory remain live; renameat
        // replaces the entry itself, never following a destination symlink.
        unsafe {
            if written.is_err() || libc::renameat(fd, temp.as_ptr(), fd, key.0.as_ptr()) != 0 {
                libc::unlinkat(fd, temp.as_ptr(), 0);
            }
        }
    }
}

pub(crate) struct Key(CString);

impl Key {
    pub(crate) fn new(kind: &'static str, identity: impl Hash) -> Self {
        let mut hash = DefaultHasher::new();
        identity.hash(&mut hash);
        Self(CString::new(format!("{kind}-{:016x}", hash.finish())).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::SystemTime};

    #[test]
    fn concurrent_atomic_writes_never_expose_a_partial_entry() {
        let root = env::temp_dir().join(format!(
            "agnost-atomic-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = Directory::open(&root).unwrap();
        let key = Key::new("test", 1);
        let values = ["x".repeat(64), "y".repeat(16000)];
        dir.write(&key, &values[0]);
        thread::scope(|scope| {
            for value in &values {
                scope.spawn(|| {
                    for _ in 0..100 {
                        dir.write(&key, value);
                    }
                });
            }
            for _ in 0..300 {
                assert!(values.contains(&dir.read(&key).unwrap()));
            }
        });
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
