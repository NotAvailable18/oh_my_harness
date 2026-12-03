//! Library face of the harness core: everything the REPL and the Tauri shell share.
//! The bin (`main.rs`) and `src-tauri` both depend on this; the agent state lives
//! in Rust, the frontend is only a renderer.

pub mod agent;
pub mod ask;
pub mod attachments;
pub mod compact;
pub mod config;
pub mod fake;
pub mod llm;
pub mod loopguard;
pub mod mcp;
pub mod metrics;
pub mod mic;
pub mod profiles;
pub mod projectinfo;
pub mod prompt;
pub mod providers;
pub mod render;
pub mod screenshots;
pub mod session;
pub mod stt;
pub mod cancel;
pub mod files;
pub mod browser;
pub mod tools;
pub mod workspaces;
