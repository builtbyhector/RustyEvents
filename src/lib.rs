//! RustyEvents's read-only event model and Windows Event Log adapter.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod domain;

#[cfg(windows)]
pub mod access;

#[cfg(windows)]
pub mod analysis;

#[cfg(windows)]
pub mod eventlog;

#[cfg(windows)]
pub mod export;

#[cfg(windows)]
pub mod indexer;

#[cfg(windows)]
pub mod paging;

#[cfg(windows)]
pub mod platform;

#[cfg(windows)]
pub mod service;

#[cfg(windows)]
pub mod storage;
