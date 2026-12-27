//! Unix terminal ownership and input framing. No terminal state survives `run`.
use std::{
    io::{self, Write},
    mem::MaybeUninit,
    time::{Duration, Instant},
};

use super::studio::{Action, Studio, Workspace};
use libc::{STDIN_FILENO as INPUT, STDOUT_FILENO as OUTPUT};

pub(super) fn check_tty() -> io::Result<()> {
    // SAFETY: isatty only inspects the supplied file descriptors.
    if unsafe { libc::isatty(INPUT) != 1 || libc::isatty(OUTPUT) != 1 } {
        return Err(io::Error::other("interactive preview requires a TTY"));
    }
    Ok(())
}

fn write(output: &[u8]) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(output)?;
    stdout.flush()
}

fn set_mode(mode: &libc::termios) -> io::Result<()> {
    loop {
        // SAFETY: mode is a complete termios for this terminal.
        if unsafe { libc::tcsetattr(INPUT, libc::TCSANOW, mode) } == 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

struct Guard(libc::termios);

impl Guard {
    fn enter() -> io::Result<Self> {
        let mut saved = MaybeUninit::uninit();
        // SAFETY: tcgetattr initializes saved on success.
        if unsafe { libc::tcgetattr(INPUT, saved.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: tcgetattr succeeded. Arm Drop before any terminal changes.
        let guard = Self(unsafe { saved.assume_init() });
        let mut raw = guard.0;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN | libc::ECHONL);
        raw.c_iflag &= !(libc::IXON | libc::ICRNL | libc::INLCR | libc::IGNCR | libc::ISTRIP);
        raw.c_oflag &= !libc::OPOST;
        raw.c_cc[libc::VMIN] = 0;
        raw.c_cc[libc::VTIME] = 0;
        set_mode(&raw)?;
        write(b"\x1b[?1049h\x1b[?25l")?;
        Ok(guard)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = write(b"\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = set_mode(&self.0);
    }
}

fn size(forced: Option<usize>) -> (usize, usize) {
    // SAFETY: TIOCGWINSZ writes one winsize; use defaults on failure or zero.
    let mut win = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    if unsafe { libc::ioctl(OUTPUT, libc::TIOCGWINSZ, &mut win) } != 0 {
        return (crate::columns(forced, 92), 24);
    }
    let live = (win.ws_col != 0).then_some(usize::from(win.ws_col));
    let cols = crate::columns(forced.or(live), 92);
    let rows = if win.ws_row == 0 {
        24
    } else {
        usize::from(win.ws_row)
    };
    (cols, rows)
}

#[derive(Default, Debug, PartialEq, Eq)]
enum Decoder {
    #[default]
    Plain,
    Escape,
    Arrow,
    OtherCsi,
    Utf8 {
        bytes: [u8; 4],
        len: usize,
    },
}

impl Decoder {
    fn push(&mut self, byte: u8) -> Option<char> {
        let prev = std::mem::take(self);
        if byte >= 0x80 {
            let (mut bytes, len) = match prev {
                Self::Utf8 { bytes, len } => (bytes, len),
                _ => ([0; 4], 0),
            };
            bytes[len] = byte;
            return match std::str::from_utf8(&bytes[..=len]) {
                Ok(s) => s.chars().next(),
                Err(e) if e.error_len().is_none() && len < 3 => {
                    *self = Self::Utf8 {
                        bytes,
                        len: len + 1,
                    };
                    None
                }
                Err(_) => None,
            };
        }
        match (prev, byte) {
            (_, 3) => Some('\x03'),
            (_, 27) => {
                *self = Self::Escape;
                None
            }
            (Self::Plain | Self::Utf8 { .. }, b) => Some(b as char),
            (Self::Escape, b'[' | b'O') => {
                *self = Self::Arrow;
                None
            }
            (Self::Arrow, b'A'..=b'D') => Some(b"kjlh"[(byte - b'A') as usize] as char),
            (Self::Arrow | Self::OtherCsi, 0x20..=0x3f) => {
                *self = Self::OtherCsi;
                None
            }
            _ => None,
        }
    }

    fn timeout(&mut self) -> Option<char> {
        (std::mem::take(self) == Self::Escape).then_some('\x1b')
    }
}

fn read(buf: &mut [u8], timeout: Duration) -> io::Result<Option<usize>> {
    let mut fd = libc::pollfd {
        fd: INPUT,
        events: libc::POLLIN,
        revents: 0,
    };
    let start = Instant::now();
    loop {
        let remaining = timeout.saturating_sub(start.elapsed());
        let ms = remaining.as_nanos().div_ceil(1_000_000) as i32;
        // SAFETY: fd refers to one live pollfd and buf is writable for buf.len().
        let ready = unsafe { libc::poll(&mut fd, 1, ms) };
        if ready == 0 {
            return Ok(None);
        }
        if ready > 0 {
            let n = unsafe { libc::read(INPUT, buf.as_mut_ptr().cast(), buf.len()) };
            if n >= 0 {
                return Ok(Some(n as usize));
            }
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
        if start.elapsed() >= timeout {
            return Ok(None);
        }
    }
}

pub(super) fn run(
    studio: &mut Studio,
    workspace: &Workspace,
    target: &str,
    forced: Option<usize>,
) -> io::Result<bool> {
    let _guard = Guard::enter()?;
    let mut decoder = Decoder::default();
    let mut buf = [0; 256];
    let mut drawn = None;
    loop {
        let (cols, rows) = size(forced);
        if drawn != Some((cols, rows)) {
            write(studio.frame(workspace, target, cols, rows).as_bytes())?;
            drawn = Some((cols, rows));
        }
        let timeout = if decoder == Decoder::Plain { 80 } else { 25 };
        let n = match read(&mut buf, Duration::from_millis(timeout))? {
            Some(0) => return Ok(false),
            Some(n) => n,
            None => {
                if decoder.timeout().is_some() {
                    return Ok(false);
                }
                continue;
            }
        };
        for key in buf[..n].iter().filter_map(|&b| decoder.push(b)) {
            match studio.key(key) {
                Action::Save => return Ok(true),
                Action::Cancel => return Ok(false),
                Action::Redraw => drawn = None,
                Action::Ignore => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_arrows_escape_and_unbound_input() {
        let mut decoder = Decoder::default();
        let keys: String = "猫\x1b[A\x1b[B\x1b[C\x1b[D\x1b[15~\x1b[1;2C\x1bOAé\tj\x03"
            .bytes()
            .filter_map(|b| decoder.push(b))
            .collect();
        assert_eq!(keys, "猫kjlhké\tj\x03");
        assert_eq!(decoder.push(27), None);
        assert_eq!(decoder.timeout(), Some('\x1b'));
        assert_eq!(decoder.timeout(), None);
        assert_eq!(decoder.push(27), None);
        assert_eq!(decoder.push(b'['), None);
        assert_eq!(decoder.timeout(), None);
        assert_eq!(decoder.push(b's'), Some('s'));
    }
}
