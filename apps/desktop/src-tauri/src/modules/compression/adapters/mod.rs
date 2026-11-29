//! Codec adapters and the registry. A new codec adds a file here, its
//! declaration in `structs/adapters.rs`, and a case in [`codec`].
pub mod afsc;

/// The codec for this Mac.
pub fn codec() -> &'static dyn crate::modules::compression::ports::codec::Codec {
    &crate::modules::compression::structs::adapters::Afsc
}
