//! Declined relay: self-hosted iroh relay + encrypted store-and-forward mailbox.
//!
//! * Feature `server` (default): the `declined-relay` binary and [`server`] module.
//! * Feature `client`: [`client::MailboxClient`] for the app (`declined-core` uses
//!   `default-features = false, features = ["client"]`).
//!
//! Wire types live in `declined_proto::mailbox`. Operator documentation: `docs/RELAY.md`.

#![forbid(unsafe_code)]

pub mod common;

#[cfg(feature = "client")]
pub mod client;

#[cfg(feature = "server")]
pub mod server;
