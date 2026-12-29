//! Win32 boundary for the permissions of the local index directory.

#![allow(unsafe_code)]

use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::Path, ptr};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
            },
            DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
            PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, Result},
};

struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the token handle exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer came from an API that documents LocalFree as its release.
        unsafe { LocalFree(Some(HLOCAL(self.0))) };
    }
}

fn user_sid() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle is always valid and the output is writable.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)? };
    let token = Token(token);
    // TOKEN_USER holds a pointer to a SID of at most 68 bytes stored after it.
    let mut buffer = [0u64; 32];
    let mut used = 0;
    // SAFETY: the u64 array is aligned for TOKEN_USER and its byte size is passed.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut used,
        )?;
    }
    let mut text = PWSTR::null();
    // SAFETY: the successful call initialized TOKEN_USER, whose SID lies in the live buffer.
    unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
    }
    let _owner = Local(text.0.cast());
    // SAFETY: the API returned a NUL-terminated string that lives until the guard drops.
    Ok(String::from_utf16_lossy(unsafe { text.as_wide() }))
}

/// Limits a directory and its present and future contents to the current user,
/// administrators and the system. Inherited permissions are discarded.
pub(crate) fn restrict_to_user(directory: &Path) -> Result<()> {
    let sddl = HSTRING::from(format!(
        "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{})",
        user_sid()?
    ));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the string is NUL-terminated and the output pointer is writable.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
    }
    let _owner = Local(descriptor.0);
    let mut present = BOOL::default();
    let mut defaulted = BOOL::default();
    let mut acl = ptr::null_mut();
    // SAFETY: the descriptor is live until the guard drops and the outputs are writable.
    unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted)? };
    let path: Vec<u16> = directory.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the path is NUL-terminated and the ACL points into the live descriptor.
    unsafe {
        SetNamedSecurityInfoW(
            PCWSTR(path.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(acl),
            None,
        )
    }
    .ok()
}
