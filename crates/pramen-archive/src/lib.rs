//! Polite downloads of scans from online archives.
//!
//! # Rules
//!
//! Archives give their scans away for free, on machines sized for people who read. Therefore:
//!
//! - **A refusal is final.** This crate never works around a refusal or a bot check: no other address, tool,
//!   header or identity, and no early retry. After HTTP 401, 403, 429, 451 or 503, a web page in place of an
//!   image, or three failures in a row, the host is left alone for a cool-down that all processes of the
//!   user share.
//! - Requests to one host are spaced out and few run at once, again counted over all processes. The owner
//!   of the computer can set another [`Pace`] for a host, within limits; a refusal stops that one just the same.
//! - Every request says it comes from `pramen` and carries nothing about the user.
//! - Only the scans somebody asked for are downloaded, and none of them twice.
//! - Addresses come from agents and web pages, so those inside a private network are refused.
//!
//! # Use
//!
//! [`fetch()`] downloads a list of [`Scan`]s into a folder. [`Client`] sends single requests under the same rules,
//! for tools that look up where the images of an archive are.
//!
//! The pacing is ported from the Python tools of [rodokmen-skill](https://github.com/sarsonj/rodokmen-skill)
//! by Jindřich Šaršon (MIT, see `NOTICE`).

mod access;
mod address;
mod client;
mod error;
mod fetch;
mod file;
mod image;
mod pace;
mod turn;

#[cfg(test)]
mod mock;

pub use access::Access;
pub use address::Address;
pub use client::Client;
pub use error::Error;
pub use fetch::{Outcome, Report, Scan, fetch};
pub use pace::{Pace, Paces};
/// The types of [`Client::send`].
pub use ureq::{AsSendBody, http::Request};

pub type Result<T> = std::result::Result<T, Error>;
