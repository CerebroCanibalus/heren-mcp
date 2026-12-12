//! Resources y prompts MCP (Fase 6): lectura sin coste de tool.
//! guidelines = referencia del worker embebida en compilacion (cero runtime);
//! status = salud global; prompts = comandos de arranque para el agente. (o(###o))

use flojo_mcp::prelude::*;
use flojo_mcp::rmcp::model::{PromptMessage, ReadResourceResult, Role};
use serde_json::json;

const GUIDELINES_MD: &str =
    include_str!("../../../opencode/skills/heren-godot/references/worker-api.md");

const GUIDELINES_HEAD: &str = "\
# Heren 6.0 — worker-first en Godot\n\
\n\
Flujo: health -> inspect -> run_script (worker transaccional) -> validate.\n\
Nunca edites .tscn/.tres a mano. Parametros: project_path siempre primero.\n\
target=\"runtime\" ejecuta contra el juego en curso (autoload HerenRuntime).\n\
\n\
";

/// Referencia completa de la API ctx (workers), captura anclada y runtime.
#[resource(
    uri = "heren://guidelines",
    name = "Heren guidelines",
    description = "Guia worker-first: API ctx, captura anclada, runtime y validacion",
    mime_type = "text/markdown"
)]
async fn guidelines_resource(uri: String) -> Result<ReadResourceResult, ToolError> {
    Ok(text_resource(
        format!("{GUIDELINES_HEAD}{GUIDELINES_MD}"),
        uri,
    ))
}

/// Salud global sin tocar el editor: peers por rol (user=editor, runtime=juego).
#[resource(
    uri = "heren://status",
    name = "Heren status",
    description = "Versiones y peers conectados (editor/runtime) por proyecto",
    mime_type = "application/json"
)]
async fn status_resource(uri: String) -> Result<ReadResourceResult, ToolError> {
    let registry = crate::registry::EditorRegistry::init_global();
    let editors = registry.connected_editors().await;
    let body = json!({
        "server": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "connected": editors
            .iter()
            .map(|(p, role, ver)| json!({
                "project_path": p,
                "role": role,
                "plugin_version": ver,
            }))
            .collect::<Vec<_>>(),
    });
    Ok(text_resource(body.to_string(), uri))
}

/// Comando de arranque: inspecciona una escena antes de tocarla.
#[prompt(
    name = "inspect_scene",
    description = "Inspecciona una escena Godot con Heren (health + inspect) y resume sin mutar"
)]
async fn inspect_scene_prompt(scene_path: String) -> Result<Vec<PromptMessage>, ToolError> {
    Ok(vec![PromptMessage::new_text(
        Role::User,
        format!(
            "Inspecciona la escena {scene_path} de este proyecto Godot con las tools heren: \
             primero health (project_path), despues inspect tier 1. Resume raiz, nodos clave, \
             animaciones/materiales/luces y cualquier problema visible. No modifiques nada."
        ),
    )])
}

/// Comando de verificacion: valida el cambio y corre la suite.
#[prompt(
    name = "verify_change",
    description = "Verifica un cambio en Godot: validate de script/escena + validate tests"
)]
async fn verify_change_prompt(target: String) -> Result<Vec<PromptMessage>, ToolError> {
    Ok(vec![PromptMessage::new_text(
        Role::User,
        format!(
            "Verifica el cambio en {target} con heren validate: primero script/scene segun aplique, \
             despues validate action=tests. Reporta solo errores reales con path y linea; \
             si todo pasa, dilo en una frase."
        ),
    )])
}
