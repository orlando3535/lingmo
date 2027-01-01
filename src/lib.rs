#![forbid(unsafe_code)]

pub mod builtins;
pub mod bytecode;
pub mod color;
pub mod compiler;
pub mod dimension;
pub mod drawing;
pub mod error;
pub mod evaluator;
pub mod examples;
pub mod export;
pub mod gltf;
pub mod ir;
pub mod kernel;
pub mod loader;
pub mod mcp;
pub mod model;
pub mod obj;
#[cfg(feature = "occt")]
pub mod occt;
pub mod parser;
pub mod render;
pub mod server;
pub mod store;
pub mod value;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn version() -> &'static str {
    VERSION
}
