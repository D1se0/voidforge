//! Wire protocol between the unprivileged GUI and the privileged helper.
//! Newline-delimited JSON. Everything the helper accepts is parsed and validated here, in pure code
//! that never touches the system (so it can be fuzzed): see [`protocol::parse_line`].
pub mod protocol;
