//! Library face of the harness core: everything the REPL and the Tauri shell share.
//! The bin (`main.rs`) and `src-tauri` both depend on this; the agent state lives
//! in Rust, the frontend is only a renderer.

// Схемы инструментов задачи 41226 раздули вложенность json! — нужен повышенный
// лимит рекурсии макровывода.
#![recursion_limit = "512"]

pub mod agent;
pub mod appcfg;
pub mod approval;
pub mod ask;
pub mod attachments;
pub mod audit;
pub mod bgjobs;
pub mod cancel;
pub mod compact;
pub mod config;
pub mod db;
pub mod computer_control;
pub mod computer_use;
pub mod events;
pub mod fake;
pub mod fileindex;
pub mod files;
pub mod job;
pub mod llm;
pub mod loopguard;
pub mod mcp;
pub mod metrics;
pub mod mic;
pub mod notes;
pub mod policy;
pub mod profiles;
pub mod projectinfo;
pub mod prompt;
pub mod providers;
pub mod redact;
pub mod render;
pub mod screenshots;
pub mod session;
pub mod shell_bridge;
pub mod skills;
pub mod stt;
pub mod subagents;
pub mod tools;
pub mod tts;
pub mod websearch;
pub mod workspaces;
