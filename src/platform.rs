//! Win32 boundary for the file dialogs and the language of the user.

#![allow(unsafe_code)]

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

use windows::{
    Win32::{
        Foundation::HWND,
        Globalization::GetUserDefaultUILanguage,
        UI::Controls::Dialogs::{
            GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER,
            OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
            OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
        UI::Input::KeyboardAndMouse::GetActiveWindow,
    },
    core::{PCWSTR, PWSTR},
};

/// Room for the paths of a multiple selection, in UTF-16 units.
const PATHS_UNITS: usize = 32 * 1024;

/// Window that a dialog belongs to and texts in the language of the interface.
#[derive(Clone, Debug)]
pub struct Dialog {
    /// Native handle of the window, or zero without one.
    pub owner: isize,
    /// Title of the dialog.
    pub title: String,
    /// Description of the type of file.
    pub description: String,
}

impl Dialog {
    /// Belongs to the active window. Call it from the UI thread.
    pub fn new(title: &str, description: &str) -> Self {
        // SAFETY: the function takes no arguments and returns null without an active window.
        let owner = unsafe { GetActiveWindow() };
        Self {
            owner: owner.0 as isize,
            title: title.into(),
            description: description.into(),
        }
    }
}

/// Reports whether Windows shows its interface to this user in Spanish.
pub fn prefers_spanish() -> bool {
    const PRIMARY_LANGUAGE: u16 = 0x3FF;
    const SPANISH: u16 = 0x0A;
    // SAFETY: the function takes no arguments and only returns a language identifier.
    unsafe { GetUserDefaultUILanguage() & PRIMARY_LANGUAGE == SPANISH }
}

fn wide(text: &str) -> Vec<u16> {
    text.replace('\0', "").encode_utf16().chain([0]).collect()
}

/// Asks for existing files. Blocks the calling thread, which cannot be the UI's.
pub(crate) fn open_files(dialog: &Dialog, extension: &str) -> Vec<PathBuf> {
    show(dialog, extension, None).map_or(Vec::new(), |buffer| split_paths(&buffer))
}

/// Asks for a destination, confirming a replacement. Blocks the calling thread.
pub(crate) fn save_file(dialog: &Dialog, extension: &str, name: &str) -> Option<PathBuf> {
    split_paths(&show(dialog, extension, Some(name))?).pop()
}

fn show(dialog: &Dialog, extension: &str, save_as: Option<&str>) -> Option<Vec<u16>> {
    let title = wide(&dialog.title);
    let extension = wide(extension);
    let mut filter = wide(&dialog.description);
    filter.extend("*.".encode_utf16());
    filter.extend(&extension);
    filter.push(0);
    let mut paths = vec![0u16; PATHS_UNITS];
    if let Some(name) = save_as {
        let name = wide(name);
        paths[..name.len()].copy_from_slice(&name);
    }
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(dialog.owner as *mut _),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(paths.as_mut_ptr()),
        nMaxFile: paths.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(extension.as_ptr()),
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // SAFETY: every pointer refers to a NUL-terminated buffer that outlives the call, the
    // filter ends with two NULs, and the output has the writable length stated.
    let accepted = unsafe {
        if save_as.is_some() {
            request.Flags |= OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut request)
        } else {
            request.Flags |= OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut request)
        }
    };
    accepted.as_bool().then_some(paths)
}

/// One path, or a directory followed by the names chosen in it, ended by an empty string.
fn split_paths(buffer: &[u16]) -> Vec<PathBuf> {
    let mut parts = buffer
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty())
        .map(|part| PathBuf::from(OsString::from_wide(part)));
    let Some(first) = parts.next() else {
        return Vec::new();
    };
    let names: Vec<_> = parts.map(|name| first.join(name)).collect();
    if names.is_empty() { vec![first] } else { names }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_or_several_chosen_files_become_complete_paths() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        assert_eq!(
            split_paths(&units("C:\\a b.evtx\0\0")),
            [PathBuf::from("C:\\a b.evtx")]
        );
        assert_eq!(
            split_paths(&units("C:\\logs\0a.evtx\0b.evtx\0\0")),
            [
                PathBuf::from("C:\\logs\\a.evtx"),
                PathBuf::from("C:\\logs\\b.evtx")
            ]
        );
        assert!(split_paths(&units("\0\0")).is_empty());
    }
}
