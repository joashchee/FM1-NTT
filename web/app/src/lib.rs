//! The app's module: everything `web/wasm` exports (the core's C API and the allocator pair) and, linked in by `build.rs`, the C host and its web platform.
//! The host's calls into the core are plain calls inside one module, so the page has a single memory and a single JIT table.

#[path = "../../wasm/src/lib.rs"]
mod core_module;
pub use core_module::*;
