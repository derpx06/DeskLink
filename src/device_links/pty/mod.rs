//! DeskLink-owned pseudo-terminal sessions.
//!
//! A session's lifetime is deliberately independent of any phone connection:
//! the reader thread drains the PTY whether or not a client is attached, so a
//! build keeps building while the phone is in a pocket.

#[cfg(test)]
mod conformance;
pub(crate) mod desk;
pub(crate) mod host;
pub(crate) mod hostd;
pub(crate) mod jobs;
pub(crate) mod launchers;
pub(crate) mod registry;
pub(crate) mod remote;
pub(crate) mod ring;
pub(crate) mod session;
#[cfg(target_os = "linux")]
pub(crate) mod system;
#[cfg(unix)]
pub(crate) mod unix;
#[cfg(not(target_os = "linux"))]
pub(crate) use crate::os::terminal as system;
