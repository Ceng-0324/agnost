use super::CollectInput;
use crate::{
    segment::{Segment, SegmentKind, Span},
    theme::Palette,
};
use std::{ffi::CStr, mem::MaybeUninit, ptr};

pub(super) fn username(uid: libc::uid_t) -> Option<String> {
    let mut record = MaybeUninit::uninit();
    let mut result = ptr::null_mut();
    let mut buf = vec![0; 1024];
    loop {
        // SAFETY: the record and buffer stay alive until pw_name is copied;
        // only read the result when getpwuid_r reports a matching entry.
        let code = unsafe {
            libc::getpwuid_r(
                uid,
                record.as_mut_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut result,
            )
        };
        if code == libc::ERANGE && buf.len() < 1024 * 1024 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if code != 0 || result.is_null() {
            return None;
        }
        // SAFETY: a successful lookup supplies a NUL-terminated name in buf.
        return Some(
            unsafe { CStr::from_ptr((*result).pw_name) }
                .to_string_lossy()
                .into_owned(),
        );
    }
}

pub(super) fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf is writable for the given length. Allow truncated names.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
        return "?".into();
    }
    let end = buf
        .iter()
        .position(|&b| b == 0 || b == b'.')
        .unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

pub(super) fn segment(input: &CollectInput, p: &Palette) -> Option<Segment> {
    if !input.is_root
        && !input.is_ssh
        && input
            .default_user
            .as_deref()
            .is_some_and(|u| !u.is_empty() && u == input.user)
    {
        return None;
    }
    let host = input.hostname.split('.').next().unwrap_or_default();
    let spans = if input.is_root {
        vec![
            Span::colored(&input.user, p.root_fg),
            Span::new(format!("@{host}")),
        ]
    } else {
        vec![Span::new(format!("{}@{host}", input.user))]
    };
    Some(Segment::new(
        SegmentKind::Context,
        p.context_bg,
        p.context_fg,
        spans,
    ))
}
