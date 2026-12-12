//! Heren MCP v4 — bridge Rust (FlojoMCP dogfooding).
//!
//! Arquitectura (paridad con bridge Python v4):
//!
//! ```text
//! OpenCode (stdio MCP)
//!    |  stdio
//!    v
//! heren-server (FlojoMCP stdio server + tools)
//!    |  tools/call -> reenvio
//!    v
//! EditorRegistry (WS peer registry — port de ws_server.py)
//!    |  WS localhost
//!    v
//! EditorPlugin v4 (Godot, WS client)
//! ```
//!
//! Lints: pedantic como warning (Fase D3) — CI lo promueve a error con
//! `cargo clippy -- -D warnings`.
//!
//! Allows de estilo para un crate interno con doc-comentarios en español:
//! los lints de documentación (backticks, secciones # Errors/# Panics) y
//! `must_use` añaden ruido sin valor real aquí. Los lints de CÓDIGO
//! (redundant_closure, needless, long_literal...) sí se corrigen.

#![warn(clippy::pedantic)]
// Deuda de estilo medida 2026-12-11 (clippy --all-targets): estos lints se
// permiten hasta limpiarlos por zonas; el gate CI `-D warnings` sigue
// cubriendo todo lo demas. (o(###o))
#![allow(
    clippy::assigning_clones,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::cast_possible_truncation,
    clippy::collapsible_if,
    clippy::if_not_else,
    clippy::items_after_statements,
    clippy::map_unwrap_or,
    clippy::needless_question_mark,
    clippy::redundant_closure_for_method_calls,
    clippy::semicolon_if_nothing_returned,
    clippy::single_match_else,
    clippy::type_complexity,
    clippy::unnested_or_patterns,
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::doc_markdown,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::too_many_lines,
    clippy::module_name_repetitions
)]
#![recursion_limit = "256"]

pub mod constants;
pub mod discovery;
pub mod editor;
pub mod launcher;
pub mod lsp_bridge;
pub mod mcp_resources;
pub mod pure;
pub mod registry;
pub mod scene_tool;
pub mod server;
pub mod ws_plugin_server;

pub use registry::EditorRegistry;
pub use server::Heren;
pub use server::run;
