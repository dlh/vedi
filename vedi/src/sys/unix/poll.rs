//! Waits for an input to have more to read.
#![allow(unsafe_code)]

use std::os::fd::{AsFd, AsRawFd};
use std::time::Duration;

/// Whether bytes have come to read from `fd` within `within`, rounded
/// down to the millisecond, with its writer still there. `false` at a
/// pipe's end: a command's output ends before the command does, and a
/// read then waits for it. `false` also for one that cannot be polled.
pub fn readable(fd: &impl AsFd, within: Duration) -> bool {
    let mut p = libc::pollfd {
        fd: fd.as_fd().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = within.as_millis().try_into().unwrap_or(libc::c_int::MAX);
    // SAFETY: `p` is one pollfd, alive for the call.
    let n = unsafe { libc::poll(&mut p, 1, ms) };
    n > 0 && p.revents & (libc::POLLIN | libc::POLLHUP) == libc::POLLIN
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    use super::*;

    #[test]
    fn readable_tells_bytes_from_the_end() {
        let ms = Duration::from_millis(1);
        let (r, mut w) = io::pipe().unwrap();
        assert!(!readable(&r, ms), "nothing written");
        w.write_all(b"a").unwrap();
        assert!(readable(&r, Duration::ZERO), "a byte written");
        let mut b = [0];
        io::Read::read_exact(&mut &r, &mut b).unwrap();
        assert!(!readable(&r, ms), "the byte read");
        drop(w);
        assert!(!readable(&r, ms), "the writer gone");
    }
}
