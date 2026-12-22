//! Visibility that follows the `unstable` feature.

/// Emits each function twice: `pub` with the `unstable` feature and
/// `pub(crate)` without it, so an item of the unstable tier cannot be
/// named by a default build (`docs/DEVELOPMENT.md`). Takes one function
/// with its attributes and documentation, written without a visibility.
macro_rules! unstable_pub {
    ($(#[$meta:meta])* fn $($rest:tt)*) => {
        $(#[$meta])*
        #[cfg(feature = "unstable")]
        pub fn $($rest)*
        $(#[$meta])*
        #[cfg(not(feature = "unstable"))]
        pub(crate) fn $($rest)*
    };
}
