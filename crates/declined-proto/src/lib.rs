//! Wire types shared by the app and the relay. No logic, no crypto primitives.
//! Every top-level frame carries a version so formats can evolve.

pub mod account;
pub mod extra;
pub mod mailbox;
pub mod wire;

/// Current protocol version for every ALPN.
pub const PROTOCOL_VERSION: u16 = 1;

pub const ALPN_MSG: &[u8] = b"declined/msg/1";
pub const ALPN_FILE: &[u8] = b"declined/file/1";
pub const ALPN_CALL: &[u8] = b"declined/call/1";
pub const ALPN_MAILBOX: &[u8] = b"declined/mailbox/1";

/// Encode any wire type with postcard.
pub fn encode<T: serde::Serialize>(v: &T) -> Result<Vec<u8>, postcard::Error> {
    postcard::to_allocvec(v)
}

/// Decode any wire type with postcard.
pub fn decode<'a, T: serde::Deserialize<'a>>(b: &'a [u8]) -> Result<T, postcard::Error> {
    postcard::from_bytes(b)
}
