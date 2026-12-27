//! One elapsed-time budget across all probes of a collector.
use std::{
    io::{self, Read},
    os::unix::{io::AsRawFd, process::CommandExt},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(super) struct Budget {
    start: Instant,
    timeout: Duration,
}

impl Budget {
    pub fn new(timeout: Duration) -> Self {
        Self {
            start: Instant::now(),
            timeout,
        }
    }

    pub fn run(&self, command: &mut Command, line: impl FnMut(&[u8])) -> bool {
        if self.start.elapsed() >= self.timeout {
            return false;
        }
        let Ok(mut child) = command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        match drain_and_wait(&mut child, self.start, self.timeout, line) {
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
            return Ok(status.success() && start.elapsed() < timeout);
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(remaining.min(Duration::from_micros(100)));
    }
}
