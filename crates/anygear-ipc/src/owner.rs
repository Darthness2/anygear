//! Checking that the service at the other end belongs to the person using this program.
//!
//! On Linux and macOS the socket is in a folder only that person can enter. Windows pipe names
//! are shared by every account on the computer, so another account could claim AnyGear's name
//! first and pose as the service. Who owns a pipe can't be faked without administrator rights,
//! so a client asks Windows for the owner before it sends anything.

use std::io;

use interprocess::local_socket::tokio::Stream;

/// The pipe was made by another account.
#[derive(thiserror::Error, Debug)]
#[error("another account on this computer is using AnyGear's connection name")]
#[cfg_attr(not(windows), allow(dead_code))]
struct NotOurs;

/// Whether connecting failed because another account holds the endpoint.
pub fn is_not_ours(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<NotOurs>())
}

#[cfg(not(windows))]
pub fn check(_: &Stream) -> io::Result<()> {
    Ok(())
}

/// Fails unless this person's account made the pipe.
#[cfg(windows)]
pub fn check(stream: &Stream) -> io::Result<()> {
    use std::os::windows::io::{AsHandle, AsRawHandle};

    let Stream::NamedPipe(pipe) = stream;
    if imp::owned_by_us(pipe.as_handle().as_raw_handle())? {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, NotOurs))
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
    use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, TokenOwner, TokenUser, OWNER_SECURITY_INFORMATION, PSID,
        TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub fn owned_by_us(object: HANDLE) -> io::Result<bool> {
        let mut owner: PSID = null_mut();
        let mut descriptor = null_mut();
        // SAFETY: `object` is an open handle, and `owner` points into `descriptor`, which is
        // freed only after `is_us` has read it.
        unsafe {
            let status = GetSecurityInfo(
                object,
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut descriptor,
            );
            if status != 0 {
                return Err(io::Error::from_raw_os_error(status as i32));
            }
            let result = is_us(owner);
            LocalFree(descriptor);
            result
        }
    }

    /// Whether `sid` is this account, or what this process owns new objects as (the
    /// Administrators group when it runs as administrator).
    ///
    /// # Safety
    /// `sid` must point to a valid SID.
    pub unsafe fn is_us(sid: PSID) -> io::Result<bool> {
        let user = token_information(TokenUser)?;
        let owner = token_information(TokenOwner)?;
        // SAFETY: each buffer holds the structure its class fills in, whose SID is in the same
        // buffer; Vec<u64> is aligned for both.
        unsafe {
            let user = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let owner = (*owner.as_ptr().cast::<TOKEN_OWNER>()).Owner;
            Ok(EqualSid(sid, user) != 0 || EqualSid(sid, owner) != 0)
        }
    }

    /// One piece of information about this process's token.
    fn token_information(class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
        let mut token: HANDLE = null_mut();
        // SAFETY: plain Win32 calls; the token is closed before returning, and the buffer is at
        // least as long as the length passed with it.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0;
            // The first call only says how much room is needed.
            GetTokenInformation(token, class, null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
            let size = (buf.len() * 8) as u32;
            let ok = GetTokenInformation(token, class, buf.as_mut_ptr().cast(), size, &mut len);
            let error = io::Error::last_os_error();
            CloseHandle(token);
            if ok == 0 {
                return Err(error);
            }
            Ok(buf)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Security::{CreateWellKnownSid, WinLocalSystemSid};

        #[test]
        fn this_account_is_us() {
            let user = token_information(TokenUser).unwrap();
            // SAFETY: the buffer holds a TOKEN_USER and outlives the call.
            unsafe {
                let sid = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                assert!(is_us(sid).unwrap());
            }
        }

        #[test]
        fn another_account_is_not_us() {
            let mut sid = [0u64; 16];
            let mut len = 128;
            // SAFETY: the buffer is longer than any SID (68 bytes).
            unsafe {
                let made = CreateWellKnownSid(
                    WinLocalSystemSid,
                    null_mut(),
                    sid.as_mut_ptr().cast(),
                    &mut len,
                );
                assert_ne!(made, 0);
                assert!(!is_us(sid.as_mut_ptr().cast()).unwrap());
            }
        }
    }
}
