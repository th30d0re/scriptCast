//! Minimal Unix `fd-lock` 4 API used by scriptCast's episode lock.
use std::{io, os::fd::AsRawFd};

pub struct RwLock<T: AsRawFd> {
    inner: T,
}

impl<T: AsRawFd> RwLock<T> {
    pub fn new(inner: T) -> Self {
        Self { inner }
    }

    pub fn try_write(&mut self) -> io::Result<Option<RwLockWriteGuard<'_, T>>> {
        let result = unsafe { libc::flock(self.inner.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if result == 0 {
            Ok(Some(RwLockWriteGuard { lock: self }))
        } else {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::WouldBlock {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

pub struct RwLockWriteGuard<'a, T: AsRawFd> {
    lock: &'a mut RwLock<T>,
}

impl<T: AsRawFd> Drop for RwLockWriteGuard<'_, T> {
    fn drop(&mut self) {
        unsafe { libc::flock(self.lock.inner.as_raw_fd(), libc::LOCK_UN) };
    }
}
