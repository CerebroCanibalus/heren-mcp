//! HerenServer â€” FlojoMCP server con las tools MCP v4 (paridad con bridge Python).
//!
//! Fase 4 enfoque paridad: cada tool reenvÃ­a al EditorPlugin v4 via
//! EditorRegistry (el bridge Python es el benchmark de comportamiento).

use flojo_mcp::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tracing::info;

use crate::editor::normalize_project_path;
use crate::pure::{args, normalize_scene_path, unwrap_result};
use crate::registry::EditorRegistry;
use crate::scene_tool::schemas::ScenePlan;

/// Contexto de escena por proyecto (fix problema sistemÃ¡tico 2026-08-04):
/// el "edited scene root" del editor cambia con la pestaÃ±a activa. Este mapa
/// recuerda el Ãºltimo scene_path por proyecto: la primera llamada con
/// scene_path fija el contexto, las siguientes se inyectan automÃ¡ticamente.
fn scene_ctx_store() -> &'static Mutex<HashMap<String, String>> {
    static CTX: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CTX.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registra el scene_path de referencia para un proyecto (sin inyectar).
fn remember_scene_context(proj: &str, scene_path: &str) {
    if !scene_path.is_empty() {
        scene_ctx_store()
            .lock()
            .unwrap()
            .insert(proj.to_string(), scene_path.to_string());
    }
}

/// Desde cuándo vemos este proyecto con el editor CORRIENDO pero SIN conectar
/// al WS (2026-09-28). Se usa para el margen de gracia del zombie: un proyecto
/// grande puede tardar más que el timeout de conexión en arrancar, y antes lo
/// matábamos y relanzábamos en bucle.
fn editor_offline_since() -> &'static Mutex<HashMap<String, std::time::Instant>> {
    static MAP: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Milisegundos que llevamos viendo el editor sin conectar (0 = recién visto).
fn offline_for_ms(project_path: &str) -> u64 {
    let mut map = editor_offline_since().lock().unwrap();
    let now = std::time::Instant::now();
    match map.get(project_path) {
        Some(t) => now.saturating_duration_since(*t).as_millis() as u64,
        None => {
            map.insert(project_path.to_string(), now);
            0
        }
    }
}

/// El editor conectó → limpiar el marcador (ya no es zombie).
fn mark_editor_online(project_path: &str) {
    editor_offline_since().lock().unwrap().remove(project_path);
}

/// 🐛 Guard de seguridad antes de CUALQUIER `close_editor` (2026-09-28).
///
/// El server nunca debe destruir trabajo sin guardar del usuario. Matar el
/// editor con escenas dirty pierde horas de trabajo y el propio código lo
/// reconocía como deuda (§0.5: "el server NUNCA mata al editor").
///
/// Devuelve `Err` con las escenas sucias si NO es seguro matar.
async fn ensure_no_unsaved_work(
    registry: &EditorRegistry,
    project_path: &str,
) -> Result<(), String> {
    let dirty = registry.dirty_scenes(project_path).await;
    if dirty.is_empty() {
        return Ok(());
    }
    Err(format!(
        "no_se_puede_cerrar_el_editor: hay {n} escena(s) con cambios sin guardar \
         ({scenes}). El server NO destruye tu trabajo — guardalas (scene/save) o \
         cerralas tu a mano, y reintenta. Si de verdad quieres que el server \
         las cierre, usa HEREN_FORCE_RELAUNCH=1.",
        n = dirty.len(),
        scenes = dirty.join(", "),
    ))
}

/// El usuario puede forzar el relanzamiento (descartando su trabajo) con
/// `HEREN_FORCE_RELAUNCH=1`. Opt-in explícito: el default es no perder nada.
fn force_relaunch_allowed() -> bool {
    std::env::var("HEREN_FORCE_RELAUNCH")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

/// AsÃ­ las ops de nodo operan SIEMPRE contra la escena objetivo, no contra
/// la pestaÃ±a que estÃ© activa en ese momento.
fn apply_scene_context(proj: &str, mut a: Value) -> Value {
    let mut g = scene_ctx_store().lock().unwrap();
    if let Some(obj) = a.as_object_mut() {
        if let Some(s) = obj.get("scene_path").and_then(|v| v.as_str()) {
            if !s.is_empty() {
                g.insert(proj.to_string(), s.to_string());
                return a;
            }
        }
        if let Some(s) = g.get(proj) {
            if !obj.contains_key("scene_path") {
                obj.insert("scene_path".into(), Value::String(s.clone()));
            }
        }
    }
    a
}

fn last_project_store() -> &'static std::sync::Mutex<Option<String>> {
    static LAST: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    LAST.get_or_init(|| std::sync::Mutex::new(None))
}
fn set_last_project(proj: &str) {
    *last_project_store().lock().unwrap() = Some(proj.to_string());
}
fn get_last_project() -> Option<String> {
    last_project_store().lock().unwrap().clone()
}

/// Server FlojoMCP: struct marcado con #[flojo_mcp].
#[flojo_mcp(
    name = "heren-server",
    version = "6.0.0",
    instructions = "Heren (Godot): para escenas, nodos y animaciones usa primero inspect y run_script (worker GDScript transaccional con ctx); nunca edites .tscn/.tres a mano. En Code Mode descubre las tools con search({namespace: \"heren\"})."
)]
pub struct Heren;

/// Resuelve el project_path: el editor conectado ES la sesión (ADR-004).
/// Sin tool de session: el primer tool call con project_path paga el auto-launch
/// (ensure_editor_connected). Fallback: explicit → last_project → único conectado → error.
async fn resolve_project(project_path: Option<&str>) -> Result<String, ToolError> {
    // 1. Parámetro explícito
    if let Some(p) = project_path {
        if !p.trim().is_empty() {
            let norm = normalize_project_path(p);
            set_last_project(&norm);
            return Ok(norm);
        }
    }
    // 2. Último proyecto usado en este proceso (entre tool calls)
    if let Some(last) = get_last_project() {
        return Ok(last);
    }
    // 3. Un solo proyecto conectado → usarlo
    let projects = crate::registry::EditorRegistry::global()
        .connected_projects()
        .await;
    if projects.len() == 1 {
        let sole = projects[0].clone();
        set_last_project(&sole);
        return Ok(sole);
    }
    // 4. Múltiples o ninguno → error con diagnóstico
    let editors = crate::registry::EditorRegistry::global()
        .connected_editors()
        .await;
    let detail = if editors.is_empty() {
        "ningún editor conectado".to_string()
    } else {
        format!(
            "proyectos conectados: {}",
            editors
                .iter()
                .map(|(p, _, _)| p.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    Err(ToolError::invalid_params(format!(
        "project_path required — {detail}. Pasa project_path explícito o abre Godot con el plugin y vuelve a llamar."
    )))
}

/// Garantiza que hay un editor conectado para `project_path`.
/// Si no hay editor Y `HEREN_AUTO_LAUNCH != 0`, lanza uno y espera conexión (timeout
/// desde `constants::EDITOR_CONNECT_TIMEOUT_MS`). Si no hay editor Y auto_launch=0,
/// retorna error claro: el usuario abre Godot con el plugin o habilita auto_launch.
///
/// Es la versión "sin sesión" del antiguo `session/open`: no hay tool de sesión;
/// el primer tool call con project_path paga el coste de launch (3-10s), los
/// siguientes son ~20ms.
///
/// Auto-reload del plugin (§0.13 W4-c, fix 2026-09-10): en CADA tool call
/// sincronizamos `addons/heren/` source → proyecto (content-aware, barato si
/// nada cambió). Si el editor YA está conectado pero el plugin cambió en
/// disco, lo matamos para forzar recarga del código nuevo (Godot no tiene
/// hot-reload de plugins — issue #11612). Esto evita que el agente trabaje
/// con un plugin stale que no conoce las tools/acciones recién añadidas.
async fn ensure_editor_connected(
    project_path: &str,
    godot_path: Option<&str>,
    registry: &EditorRegistry,
) -> Result<(), ToolError> {
    // Discovery (fix 2026-09-18): escribir `.heren/server_port.json` EN EL PROYECTO
    // (no en CWD) para que el editor sepa reconectar al server correcto.
    // Solo se ejecuta cuando hay un project_path real (primer tool call con proyecto).
    let port = ws_port();
    crate::discovery::write_discovery(&std::path::PathBuf::from(project_path), port);

    // 1. SIEMPRE sync source → proyecto (content-aware, barato si no cambió).
    let (plugin_changed, _sync_msg) = crate::launcher::ensure_plugin_installed(project_path);

    // 2. Si editor conectado y plugin al día → fast path (~0ms).
    if registry.has_editor(project_path).await {
        mark_editor_online(project_path);
        if !plugin_changed {
            return Ok(());
        }
        // Plugin stale: matar editor para que el path de launch siguiente
        // arranque con el código nuevo. El registry también debe olvidarlo.
        //
        // 🚨 2026-09-28: matar el editor PIERDE escenas sin guardar. El propio
        // código lo reconocía como deuda. Ahora es opt-in explícito.
        if let Err(reason) = ensure_no_unsaved_work(registry, project_path).await {
            if !force_relaunch_allowed() {
                return Err(ToolError::internal(reason));
            }
            info!(
                project_path,
                "HEREN_FORCE_RELAUNCH=1: cerrando el editor con escenas sin guardar ({reason})"
            );
        }
        info!(
            project_path,
            "plugin changed on disk; killing running editor to reload new code (Godot #11612)"
        );
        crate::launcher::close_editor(project_path);
        mark_editor_online(project_path); // el editor va a morir: no es zombie
        // Esperar kill real (taskkill es async en Windows).
        let kill_deadline = std::time::Instant::now()
            + std::time::Duration::from_millis(crate::constants::EDITOR_KILL_WAIT_MS * 2);
        while std::time::Instant::now() < kill_deadline {
            if !crate::launcher::is_editor_running(project_path) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        // El registry olvida al editor cuando el WS se cierra (ver
        // ws_plugin_server); aquí solo esperamos el timeout natural o el
        // próximo has_editor lo verá como false.
        // ⚠️ Nota: si la escena tiene cambios sin guardar (dirty), el agente
        // los PIERDE al matar el editor. Para uso personal es aceptable; para
        // producción habría que chequear dirty_set del registry y warnear.
    }

    // 3. Si llegamos aquí sin editor → lanzar.
    let auto_launch = std::env::var("HEREN_AUTO_LAUNCH")
        .map(|v| v != "0" && v.to_lowercase() != "false")
        .unwrap_or(true);
    if !auto_launch {
        return Err(ToolError::internal(format!(
            "no_editor_connected: {project_path} y HEREN_AUTO_LAUNCH=0. \
             Abre Godot con el plugin o habilita auto_launch."
        )));
    }
    // 🐛 Grace period del zombie (2026-09-28): si el editor está CORRIENDO
    // pero no conecta, puede estar arrancando (proyecto grande importando
    // recursos / compilando shaders). Antes lo matábamos de inmediato y lo
    // relanzábamos → bucle de kill+launch en cada tool call.
    if crate::launcher::is_editor_running(project_path) {
        let waited = offline_for_ms(project_path);
        // Esperar DENTRO de la llamada (2026-12-10): antes se devolvia
        // editor_arrancando y el agente reintentaba a ciegas en cada tool
        // call. El plugin reconecta solo via discovery (~1s); si tras el
        // margen sigue sin conectar, es zombie confirmado y se relanza.
        let remaining_ms = crate::constants::EDITOR_ZOMBIE_GRACE_MS.saturating_sub(waited);
        if wait_for_editor_connected(registry, project_path, remaining_ms).await {
            mark_editor_online(project_path);
            return Ok(());
        }
        // Margen agotado → zombie confirmado. Sigue el kill de launch_editor.
        info!(
            project_path,
            waited_ms = waited,
            "zombie confirmado tras el margen de gracia; relanzando el editor"
        );
    } else {
        // No hay proceso: el editor murió al arrancar (crash). Puede relanzarse.
        mark_editor_online(project_path);
    }

    // 🐛 Nunca destruir trabajo sin guardar, ni siquiera relanzando.
    if let Err(reason) = ensure_no_unsaved_work(registry, project_path).await {
        if !force_relaunch_allowed() {
            return Err(ToolError::internal(reason));
        }
    }

    let port = ws_port();
    let outcome = crate::launcher::launch_editor(project_path, port, godot_path, false);
    if !outcome.launched {
        return Err(ToolError::internal(format!(
            "launch_failed: {} (proyecto={})",
            outcome.msg, project_path
        )));
    }
    // Tras lanzar, esperar el margen completo (no solo CONNECT_TIMEOUT):
    // un proyecto grande importa recursos y compila shaders al arrancar, y
    // el timeout corto solo obligaba al agente a reintentar a ciegas.
    let wait_ms = crate::constants::EDITOR_ZOMBIE_GRACE_MS;
    if wait_for_editor_connected(registry, project_path, wait_ms).await {
        mark_editor_online(project_path);
        return Ok(());
    }
    Err(ToolError::internal(format!(
        "editor lanzado pero NO conecto al WS server en {wait_ms}ms. \
         Posibles causas: crash al arrancar, plugin con SCRIPT ERROR, puerto WS ocupado. \
         Usa health (diagnose=true) para el debugger unificado."
    )))
}

/// Espera dentro de la llamada actual a que el editor conecte al WS
/// (poll cada 250 ms). True si conecto antes del deadline.
async fn wait_for_editor_connected(
    registry: &EditorRegistry,
    project_path: &str,
    timeout_ms: u64,
) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
    loop {
        if registry.has_editor(project_path).await {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}

/// Forward a un peer con rol runtime (Fase 4). NO auto-lanza editor: el
/// runtime es el juego que el usuario lanzo con el autoload HerenRuntime.
async fn forward_runtime(
    registry: &EditorRegistry,
    project_path: &str,
    tool_name: &str,
    args: Value,
) -> Result<Value, ToolError> {
    if !registry.has_editor_with_role(project_path, "runtime").await {
        return Err(ToolError::invalid_params(format!(
            "runtime_no_conectado: no hay juego conectado para {project_path}. \
             Anade el autoload HerenRuntime (res://addons/heren/runtime/heren_runtime.gd) \
             al proyecto, lanza el juego y reintenta; o usa target=editor (defecto)."
        )));
    }
    let raw = registry
        .call_tool_with_role(tool_name, args, project_path, Some("runtime"))
        .await
        .map_err(ToolError::internal)?;
    Ok(unwrap_result(&raw))
}

/// Reenvía tools/call al editor y devuelve el resultado desenvuelto.
/// Sin role routing (la tool session que lo gestionaba ya no existe):
/// el primer editor conectado para el proyecto recibe la tool.
async fn forward(
    registry: &EditorRegistry,
    project_path: &str,
    tool_name: &str,
    args: Value,
) -> Result<Value, ToolError> {
    ensure_editor_connected(project_path, None, registry).await?;
    let raw = registry
        .call_tool(tool_name, args, project_path)
        .await
        .map_err(ToolError::internal)?;
    Ok(unwrap_result(&raw))
}

/// ReenvÃ­a una MUTACIÃ“N (tool que modifica el Ã¡rbol del editor) y marca la
/// escena como dirty. RediseÃ±o persistencia 2026-08-07: el server recuerda
/// quÃ© escenas tienen cambios sin guardar â†’ scene/save limpia el dirty.
async fn forward_mutating(
    registry: &EditorRegistry,
    project_path: &str,
    tool_name: &str,
    args: Value,
    scene_path: &str,
) -> Result<Value, ToolError> {
    // ⚠️ NO llamamos `ensure_editor_connected` aquí: `forward` ya lo hace
    // (server.rs:211). Llamarlo dos veces duplicaba el sync del plugin y
    // —peor— si la primera pasada mataba el editor por plugin stale, la
    // segunda lo relanzaba otra vez (doble launch por tool call).
    let result = forward(registry, project_path, tool_name, args).await?;
    // Marcar/limpiar dirty segun el resultado (ok=true) y el scene_path.
    if !scene_path.is_empty() {
        let ok = result
            .get("ok")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if ok {
            // `scene/save` deja la escena limpia; cualquier otra mutacion la
            // ensucia. Sin esta distincion, el guard anti-relaunch (2026-09-28)
            // veria "sin guardar" en un proyecto recien guardado y bloquearia
            // el relanzamiento para siempre.
            if tool_name == "scene/save" {
                registry.clear_dirty_scene(project_path, scene_path).await;
            } else {
                registry.mark_dirty(project_path, scene_path).await;
            }
        }
    }
    Ok(result)
}

/// Lee el puerto WS (default 9099). SIEMPRE cacheado con OnceLock.
/// Discovery (fix 2026-09-03): el caller escribe `.heren/server_port.json`
/// para que el editor sepa reconectar al server correcto.
fn ws_port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        let base = std::env::var("HEREN_WS_ADDR")
            .ok()
            .and_then(|a| a.rsplit(':').next().map(std::string::ToString::to_string))
            .and_then(|p| p.parse().ok())
            .unwrap_or(crate::constants::WS_PORT_BASE);
        // HEREN_WS_ADDR explícito → respetar sin buscar (el usuario lo fijó).
        if std::env::var("HEREN_WS_ADDR").is_ok() {
            return base;
        }
        // Buscar puerto libre partiendo de 9099 (otra sesión puede tenerlo).
        for port in base..base + 20 {
            if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
                return port;
            }
        }
        base // todos ocupados: improbable; el bind fallará con error claro
    })
}

// ============================================================
// HEALTH — reemplaza la antigua tool session. Sin lifecycle (Fennara-style):
// el primer tool call con project_path paga el auto-launch; los siguientes ~20ms.
// HEREN_AUTO_LAUNCH=0 deshabilita el auto-launch (el usuario abre Godot manualmente).
// ============================================================

#[tool(
    description = "Health check del server y de los editores conectados. Con diagnose=true ejecuta el debugger unificado (integridad plugin + grafo headless en sandbox). Sin project_path: estado global (versiones, conexiones, env vars). Con project_path: detalle de ese proyecto (conexión, versiones, dirty, unexpected_close). La conexión de editores es AUTO-MANAGIDA: no hay tool session — el server lanza el editor si hace falta.",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[allow(clippy::too_many_arguments)]
async fn health(
    project_path: Option<String>,
    godot_path: Option<String>,
    diagnose: Option<bool>,
) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    let source = crate::launcher::source_plugin_version();
    let editors = registry.connected_editors().await;
    let connected_projects: Vec<String> = editors.iter().map(|(p, _, _)| p.clone()).collect();

    // Plugins stale (editor con version != source).
    let mut stale: Vec<Value> = Vec::new();
    for (proj, _, live_ver) in &editors {
        if let (Some(live), Some(src)) = (live_ver.as_ref(), source.as_ref()) {
            if live != src {
                stale.push(json!({
                    "project_path": proj,
                    "plugin_version_editor": live,
                    "plugin_version_source": src,
                    "remedy": "cierra y reabre Godot para recargar el plugin con el codigo nuevo",
                }));
            }
        }
    }

    // Config: env vars que afectan el comportamiento.
    let auto_launch = std::env::var("HEREN_AUTO_LAUNCH")
        .map(|v| v != "0" && v.to_lowercase() != "false")
        .unwrap_or(true);
    let default_project_env = std::env::var("HEREN_DEFAULT_PROJECT").ok();
    let last_project = get_last_project();

    let mut result = json!({
        "ok": true,
        "server": "heren-server (Rust)",
        "version": env!("CARGO_PKG_VERSION"),
        "connected_projects": connected_projects,
        "editor_count": editors.len(),
        "plugin_source_version": source,
        "stale_editors": stale,
        "auto_launch": auto_launch,
        "default_project_env": default_project_env,
        "last_project": last_project,
    });

    // Detalle por proyecto si se pidió.
    if let Some(p) = project_path.as_deref() {
        let proj = resolve_project(Some(p)).await?;
        if !registry.has_editor(&proj).await {
            ensure_editor_connected(&proj, godot_path.as_deref(), registry).await?;
        }
        let connected = registry.has_editor(&proj).await;
        let installed = crate::launcher::read_plugin_version(&proj);
        let live = registry.editor_plugin_version(&proj).await;
        let is_stale = matches!((&live, &source), (Some(l), Some(s)) if l != s);
        let dirty = registry.dirty_scenes(&proj).await;
        let unexpected = registry.unexpected_close(&proj).await;
        let stale_msg = if is_stale {
            "El editor corre una version ANTIGUA del plugin. Cierra y reabre Godot para recargar el codigo nuevo."
        } else {
            ""
        };
        result["project"] = json!({
            "project_path": proj,
            "connected": connected,
            "plugin_version_source": source,
            "plugin_version_installed": installed,
            "plugin_version_editor": live,
            "plugin_stale": is_stale,
            "plugin_stale_remedy": stale_msg,
            "dirty_scenes": dirty,
            "runtime_connected": registry.has_editor_with_role(&proj, "runtime").await,
            "unexpected_close": unexpected.is_some(),
            "unexpected_close_dirty": unexpected.unwrap_or_default(),
        });
    }

    // Diagnose opcional: valida el plugin del proyecto en sandbox headless.
    if diagnose.unwrap_or(false) {
        let proj = match project_path.as_deref() {
            Some(p) => resolve_project(Some(p)).await?,
            None => match get_last_project() {
                Some(p) if std::path::Path::new(&p).join("project.godot").exists() => p,
                _ => String::new(),
            },
        };
        if proj.is_empty() {
            result["diagnose"] = json!({
                "skipped": "no project_path and no resolvable last_project"
            });
        } else {
            let diag = crate::launcher::validate_plugin_graph(&proj, godot_path.as_deref());
            result["diagnose"] = json!({
                "project_path": proj,
                "ok": diag.ok,
                "errors": diag.errors,
                "output_tail": diag.output_tail,
            });
        }
    }
    Ok(result)
}

// ============================================================
// SCENE
// ============================================================
// SCENE
// ============================================================

// allow: los parámetros los dicta el schema MCP de la tool unificada.
#[allow(clippy::too_many_arguments)]
#[tool(
    description = "Escenas (superficie minima worker-first): open|create|save|list. open/save sin scene_path usan la escena del editor; list enumera las abiertas. Para mutar contenido usa run_script; para ver el arbol, inspect.",
    read_only_hint = false,
    destructive_hint = true,
    open_world_hint = false
)]
async fn scene(
    action: String,
    project_path: Option<String>,
    scene_path: Option<String>,
    output_path: Option<String>,
    root_type: Option<String>,
    root_name: Option<String>,
    instance_scene: Option<String>,
    instance_current: Option<bool>,
) -> Result<Value, ToolError> {
    if !matches!(action.as_str(), "open" | "create" | "save" | "list") {
        return Err(ToolError::invalid_params(format!(
            "unknown scene action: {action} (open|create|save|list)"
        )));
    }
    let proj = resolve_project(project_path.as_deref()).await?;
    let registry = EditorRegistry::global();
    let explicit_path = scene_path
        .clone()
        .map(|p| normalize_scene_path(&p))
        .unwrap_or_default();
    let scene_path = scene_path.as_deref().map(normalize_scene_path);
    let a = args(&[
        (
            "scene_path",
            scene_path.as_deref().map(|s| Value::String(s.to_string())),
        ),
        (
            "output_path",
            output_path
                .map(|p| normalize_scene_path(&p))
                .map(Value::String),
        ),
        ("root_type", root_type.map(Value::String)),
        ("root_name", root_name.map(Value::String)),
        (
            "instance_scene",
            instance_scene
                .as_deref()
                .map(normalize_scene_path)
                .map(Value::String),
        ),
        ("instance_current", instance_current.map(Value::Bool)),
    ]);
    let a = if action == "save" || action == "open" {
        apply_scene_context(&proj, a)
    } else {
        remember_scene_context(&proj, &explicit_path);
        a
    };
    // Regla 1: antes de destruir un arbol dirty -> guardar.
    if action == "open" {
        if let Some(p) = scene_path.as_deref() {
            let dirty = registry.dirty_scenes(&proj).await;
            if dirty.iter().any(|d| d == p) {
                let saved = forward(registry, &proj, "scene/save", json!({"scene_path": p})).await;
                if let Ok(v) = &saved {
                    if v.get("ok")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false)
                    {
                        registry.clean_dirty(&proj, p).await;
                    }
                }
            }
        }
    }
    let handler = if action == "list" {
        "scene/get_open_scenes".to_string()
    } else {
        format!("scene/{action}")
    };
    let result = forward(registry, &proj, &handler, a).await?;
    match action.as_str() {
        "save" => {
            if let Some(p) = scene_path.as_deref() {
                if result
                    .get("ok")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
                {
                    registry.clean_dirty(&proj, p).await;
                }
            }
        }
        "create" => {
            remember_scene_context(&proj, &explicit_path);
        }
        _ => {}
    }
    Ok(result)
}

// ============================================================
// SCENE — sub-comandos Planning (Fase 1 §0.8: single source of truth)
// ============================================================
// Helpers INTERNOS invocados desde la tool `scene`. NO son tools MCP propias.
// State (plan, qa, lock) vive en HerenSceneRegistry (plugin). El server solo
// ejecuta la lógica pure (coder, validator) y coordina forward al plugin.

// scene/plan: lee plan_file, lo envía al plugin (state source-of-truth).
#[allow(dead_code)]
async fn scene_plan_action(
    proj: &str,
    scene_path: Option<&str>,
    plan_file: Option<&str>,
    _agent_id: Option<&str>,
) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    // Sin plan_file → devolver ejemplo canónico auto-documentado.
    let Some(file) = plan_file else {
        return Ok(serde_json::json!({
            "ok": true,
            "hint": "escribe este JSON (ajustándolo) a un archivo y llama scene(action=\"plan\", plan_file=\"<path>\")",
            "example": crate::scene_tool::schemas::example_plan(),
            "notes": {
                "steps_action": "add_node|set_transform|add_resource|connect_signal|instantiate_template|remove_node|duplicate_node",
                "generic_step": "Para animación/esqueleto/shaders/tilemaps: {id, tool, action, args} — el agente conoce las tools de tools/list",
                "verification_kind": "node_count|bbox_max|bbox_min|script_attached|resource_exists|signal_connected|node_exists|property_value",
                "tolerance": "OBLIGATORIO en cada verification target",
                "workplane": "XZ (3D mundo) | XY (UI/pantalla)",
                "local_pos": "coords de MUNDO directas + workplane_offset; sin swaps",
                "properties": "cualquier prop del inspector: colores {r,g,b,a}, vectores {x,y,z}, arrays, paths res:// (recursos por PATH, nunca inline)",
                "precedence": "properties explícitas SOBREESCRIBEN local_pos/local_rot/local_scale/resource_path derivados"
            }
        }));
    };
    let path = resolve_plan_file_path(proj, file);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ToolError::invalid_params(format!("no se pudo leer plan_file '{path}': {e}"))
    })?;
    let plan: ScenePlan = serde_json::from_str(&text).map_err(|e| {
        ToolError::invalid_params(format!("plan_file '{path}' no es un ScenePlan válido: {e}"))
    })?;
    let plan_scene_path = plan.scene_path.clone();
    let steps = plan.steps.len();
    let verifications = plan.verification.len();
    // Validar contra scene_path explícito si viene (protección: agente no
    // puede escribir plan de otra escena).
    if let Some(req_p) = scene_path {
        if req_p != plan_scene_path {
            return Err(ToolError::invalid_params(format!(
                "scene_path '{req_p}' no coincide con plan.scene_path '{plan_scene_path}'"
            )));
        }
    }
    // Forward al plugin: el plugin persiste el plan en su registry + disco.
    let response = forward(
        registry,
        proj,
        "scene/plan",
        json!({
            "scene_path": plan_scene_path,
            "plan": serde_json::to_value(&plan)?,
        }),
    )
    .await?;
    Ok(serde_json::json!({
        "ok": response.get("ok").and_then(Value::as_bool).unwrap_or(false),
        "warnings": response.get("warnings").cloned().unwrap_or(json!([])),
        "scene_path": plan_scene_path,
        "steps_count": steps,
        "verification_count": verifications,
        "next": "scene(action=\"orchestrate\") ejecuta el batch; luego validate y commit"
    }))
}

// scene/orchestrate: lee plan del plugin, ejecuta coder pure-logic, forwardea calls.
#[allow(dead_code)]
async fn scene_orchestrate_action(
    proj: &str,
    scene_path: Option<&str>,
    agent_id: Option<&str>,
    dry_run: bool,
) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    // 1. Resolver scene_path: usar el explícito, o el del primer lock activo.
    let resolved_scene_path = resolve_planning_scene_path(proj, scene_path).await?;
    // 2. Forward: leer plan del plugin.
    let plan_resp = forward(
        registry,
        proj,
        "scene/get_plan",
        json!({
            "scene_path": resolved_scene_path,
        }),
    )
    .await?;
    let plan_json: serde_json::Value = plan_resp.get("plan").cloned().unwrap_or(json!({}));
    if plan_json.is_null() || plan_json.as_object().is_none_or(serde_json::Map::is_empty) {
        return Err(ToolError::invalid_params(format!(
            "no hay plan escrito para '{resolved_scene_path}' — llama scene(action=\"plan\", plan_file=\"...\") primero"
        )));
    }
    let plan: ScenePlan = serde_json::from_value(plan_json)
        .map_err(|e| ToolError::internal(format!("plan del plugin corrupto: {e}")))?;
    // 3. Cargar contexto (necesario para el coder).
    let context = load_scene_context_from_plugin(proj, &resolved_scene_path).await?;
    // 4. Coder pure-logic: traduce plan → calls.
    let calls = crate::scene_tool::coder::SceneCoder::plan_to_mcp_calls(&plan, &context);
    let executed_steps: Vec<String> = calls.iter().map(|c| c.description.clone()).collect();
    let coords: Vec<Value> = calls
        .iter()
        .map(|c| serde_json::to_value(&c.args).unwrap_or(Value::Null))
        .collect();
    // 5. dry_run: devolver preview sin mutar.
    if dry_run {
        return Ok(json!({
            "ok": true,
            "dry_run": true,
            "executed_steps": executed_steps,
            "coords": coords,
            "warnings": ["dry_run: NINGÚN step fue ejecutado"],
        }));
    }
    // 6. Ejecutar calls vía forward al plugin (continue-on-error, P-B9).
    // Cada call exitosa se sigue de un get_info del node afectado para que
    // el agente reciba coords POST-APPLY en JSON estructurado.
    let mut warnings: Vec<String> = Vec::new();
    let mut applied = 0usize;
    let mut per_step_state: Vec<Value> = Vec::with_capacity(calls.len());
    let total = calls.len();
    let _ = agent_id; // (mantenido para signatura)
    for call in calls {
        // Extraer campos ANTES de forward (call.args se mueve).
        let node_path: Option<String> = call
            .args
            .get("node_path")
            .and_then(|v| v.as_str())
            .map(String::from);
        let parent_path: Option<String> = call
            .args
            .get("parent_path")
            .and_then(|v| v.as_str())
            .map(String::from);
        let node_name: Option<String> = call
            .args
            .get("node_name")
            .and_then(|v| v.as_str())
            .map(String::from);
        let action: Option<String> = call
            .args
            .get("action")
            .and_then(|v| v.as_str())
            .map(String::from);
        let post_position: Option<Value> = call
            .args
            .get("properties")
            .and_then(|p| p.get("position"))
            .cloned();

        let apply_result = forward(registry, proj, &call.tool, call.args).await;
        match apply_result {
            Ok(_) => applied += 1,
            Err(e) => {
                warnings.push(format!(
                    "step '{}' falló ({}): {} — los steps previos SÍ se aplicaron",
                    call.step_id, call.description, e
                ));
                per_step_state.push(json!({
                    "step_id": call.step_id,
                    "applied": false,
                    "error": e.to_string(),
                }));
                continue;
            }
        }
        // Para AddNode el nodo todavía no existe — coords post = posición asignada.
        if call.tool == "node" && action.as_deref() == Some("add") {
            per_step_state.push(json!({
                "step_id": call.step_id,
                "applied": true,
                "node_path": format!("{}/{}", parent_path.as_deref().unwrap_or("."), node_name.as_deref().unwrap_or("?")),
                "coords": {"position": post_position.unwrap_or(json!(null))},
            }));
            continue;
        }
        // Para el resto de calls que afectan geometría, leer coords reales.
        let lookup_path = node_path.clone().or_else(|| {
            parent_path.as_ref().zip(node_name.as_ref()).map(|(p, n)| {
                if p == "." {
                    n.clone()
                } else {
                    format!("{p}/{n}")
                }
            })
        });
        if let Some(path) = lookup_path {
            // get_info devuelve coords via node_query/get_info.
            let info = forward(
                registry,
                proj,
                "node_query/get_info",
                json!({
                    "scene_path": resolved_scene_path,
                    "node_path": path,
                }),
            )
            .await;
            let coords = info
                .ok()
                .and_then(|v| v.get("coords").cloned())
                .unwrap_or(json!(null));
            per_step_state.push(json!({
                "step_id": call.step_id,
                "applied": true,
                "node_path": path,
                "coords": coords,
            }));
        } else {
            per_step_state.push(json!({
                "step_id": call.step_id,
                "applied": true,
            }));
        }
    }
    if applied > 0 {
        registry.mark_dirty(proj, &resolved_scene_path).await;
    } else {
        warnings.push(format!(
            "P-B9: 0/{total} calls pasaron — escena NO marcada como dirty"
        ));
    }
    Ok(json!({
        "ok": true,
        "applied": applied,
        "total": total,
        "executed_steps": executed_steps,
        "coords": coords,
        "applied_state": per_step_state,
        "warnings": warnings,
    }))
}

// scene/validate: refresca contexto, ejecuta validator pure-logic, persiste QA report.
#[allow(dead_code)]
async fn scene_validate_action(
    proj: &str,
    scene_path: Option<&str>,
    _agent_id: Option<&str>,
    engine: Option<&str>,
) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    let resolved_scene_path = resolve_planning_scene_path(proj, scene_path).await?;
    let engine_filter = engine.unwrap_or("all");
    // Cargar plan del plugin.
    let plan_resp = forward(
        registry,
        proj,
        "scene/get_plan",
        json!({
            "scene_path": resolved_scene_path,
        }),
    )
    .await?;
    let plan_json: serde_json::Value = plan_resp.get("plan").cloned().unwrap_or(json!({}));
    if plan_json.as_object().is_none_or(serde_json::Map::is_empty) {
        return Err(ToolError::invalid_params(format!(
            "no hay plan para '{resolved_scene_path}' — llama scene(action=\"plan\", ...) primero"
        )));
    }
    let plan: ScenePlan = serde_json::from_value(plan_json)
        .map_err(|e| ToolError::internal(format!("plan corrupto: {e}")))?;
    // Refrescar contexto desde el editor vivo (P0b).
    let context = load_scene_context_from_plugin(proj, &resolved_scene_path).await?;
    // Validator pure-logic.
    let mut qa_report = crate::scene_tool::validator::SceneValidator::validate_scene(
        &plan,
        &context,
        &ValidatorClientAdapter {
            project_path: proj.to_string(),
        },
    )
    .await;
    // Engine filter (P-M7).
    if engine_filter == "a" {
        qa_report.engine_b = crate::scene_tool::schemas::EngineReport {
            engine_name: "skipped (engine=a)".to_string(),
            results: vec![],
            summary: "Skipped by engine filter".to_string(),
            warnings: vec![],
            errors: vec![],
        };
    } else if engine_filter == "b" {
        qa_report.engine_a = crate::scene_tool::schemas::EngineReport {
            engine_name: "skipped (engine=b)".to_string(),
            results: vec![],
            summary: "Skipped by engine filter".to_string(),
            warnings: vec![],
            errors: vec![],
        };
    }
    // Fase 5: validar GenericSteps contra schema del plugin.
    let tool_schemas = fetch_tool_schemas().await;
    let generic_details =
        crate::scene_tool::validator::SceneValidator::validate_generic_steps(&plan, &tool_schemas);
    if !generic_details.is_empty() {
        qa_report
            .engine_a
            .results
            .extend(generic_details.iter().cloned());
        let any_fail = generic_details.iter().any(|d| !d.passed);
        if any_fail {
            qa_report.error_type = crate::scene_tool::schemas::ErrorType::Topology;
            qa_report.passed = false;
        }
    }
    // Persistir QA report en plugin (single source of truth).
    let _ = forward(
        registry,
        proj,
        "scene/set_qa_report",
        json!({
            "scene_path": resolved_scene_path,
            "qa_report": serde_json::to_value(&qa_report)?,
        }),
    )
    .await;
    Ok(serde_json::to_value(
        &crate::scene_tool::schemas::SceneValidateResponse { qa_report },
    )?)
}

// scene/commit: forward al plugin (que guarda + libera lock en su registry).
#[allow(dead_code)]
async fn scene_commit_action(
    proj: &str,
    scene_path: Option<&str>,
    _agent_id: Option<&str>,
    save: bool,
) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    let resolved_scene_path = resolve_planning_scene_path(proj, scene_path).await?;
    // F2: descartar cambios sin aviso = pérdida silenciosa.
    if !save {
        let st_resp = forward(
            registry,
            proj,
            "scene/status",
            json!({
                "scene_path": resolved_scene_path,
            }),
        )
        .await?;
        let dirty = st_resp
            .get("status")
            .and_then(|s| s.get("dirty"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if dirty {
            return Err(ToolError::invalid_params(
                "la escena tiene cambios SIN guardar (dirty:true) — pasa save=true para persistirlos, o scene(action=\"open\") de nuevo para descartarlos conscientemente",
            ));
        }
    }
    let response = forward(
        registry,
        proj,
        "scene/commit",
        json!({
            "scene_path": resolved_scene_path,
            "save": save,
        }),
    )
    .await?;
    // Limpiar dirty en el registry server-side si save OK.
    if save && response.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        registry.clean_dirty(proj, &resolved_scene_path).await;
    }
    Ok(response)
}

// scene/status: forward al plugin (single source of truth).
#[allow(dead_code)]
async fn scene_status_action(proj: &str, scene_path: Option<&str>) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    let Some(p) = scene_path else {
        // Sin scene_path → forward list (alias).
        return forward(registry, proj, "scene/list", json!({})).await;
    };
    forward(
        registry,
        proj,
        "scene/status",
        json!({
            "scene_path": p,
        }),
    )
    .await
}

// scene/list: forward al plugin.
#[allow(dead_code)]
async fn scene_list_action(proj: &str) -> Result<Value, ToolError> {
    let registry = EditorRegistry::global();
    forward(registry, proj, "scene/list", json!({})).await
}

// Resuelve la escena objetivo: explícita si viene, si no la única con lock activo.
// Pide al plugin vía scene/list y devuelve la primera; si no hay ninguna, error.
async fn resolve_planning_scene_path(
    proj: &str,
    scene_path: Option<&str>,
) -> Result<String, ToolError> {
    if let Some(p) = scene_path {
        return Ok(p.to_string());
    }
    let registry = EditorRegistry::global();
    let list_resp = forward(registry, proj, "scene/list", json!({})).await?;
    let scenes = list_resp
        .get("scenes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let first = scenes.first()
        .and_then(|s| s.get("scene_path").and_then(Value::as_str))
        .ok_or_else(|| {
            ToolError::invalid_params(
                "No active scene in plugin-registry — llama scene(action=\"open\", scene_path=...) antes de planificar"
            )
        })?;
    Ok(first.to_string())
}

// Carga el SceneContext desde el plugin (forward a scene/get_edited_scene_root + node/get_children).
async fn load_scene_context_from_plugin(
    proj: &str,
    scene_path: &str,
) -> Result<crate::scene_tool::schemas::SceneContext, ToolError> {
    let registry = EditorRegistry::global();
    // Forward scene/open primero (asegura pestaña activa).
    let _ = forward(
        registry,
        proj,
        "scene/open",
        json!({
            "scene_path": scene_path,
        }),
    )
    .await;
    let root = forward(registry, proj, "scene/get_edited_scene_root", json!({})).await?;
    let nodes_result = forward(
        registry,
        proj,
        "node/get_children",
        json!({
            "node_path": ".",
            "recursive": true,
            "scene_path": scene_path,
        }),
    )
    .await?;
    Ok(build_scene_context(scene_path, &root, &nodes_result))
}

/// Fase 5: obtiene los schemas de todas las tools del plugin vía FlojoTester.
/// Retorna HashMap<tool_name, schema_json>. Cacheada en estático.
async fn fetch_tool_schemas() -> std::collections::HashMap<String, Value> {
    use flojo_mcp::prelude::FlojoTester;
    let tester = FlojoTester::with_context(Heren::new(), Context::default());
    let tools = tester.list_tools().await.unwrap_or_default();
    let mut map = std::collections::HashMap::new();
    for tool in tools {
        let name = tool.name.to_string();
        let schema = serde_json::to_value(&tool.input_schema).unwrap_or(Value::Null);
        map.insert(name, schema);
    }
    map
}

/// Resuelve el path de un plan_file: absoluto tal cual; `res://...` o ruta
/// relativa se anclan al directorio del proyecto activo.
fn resolve_plan_file_path(proj: &str, file: &str) -> String {
    let normalized = file.replace('\\', "/");
    if std::path::Path::new(&normalized).is_absolute() {
        normalized
    } else {
        let relative = normalized
            .strip_prefix("res://")
            .unwrap_or(&normalized)
            .trim_start_matches('/');
        format!("{proj}/{relative}")
    }
}

/// Resuelve la escena objetivo: usa la versión async `resolve_planning_scene_path`
/// definida en el cuerpo de `scene`. Esta función sync queda como alias
/// deprecated (no se invoca desde ningún path nuevo).
#[allow(dead_code)]
fn _resolve_planning_scene_deprecated(
    _scene_path: Option<&str>,
    _action: &str,
) -> Result<String, ToolError> {
    Err(ToolError::invalid_params(
        "deprecated — use resolve_planning_scene_path (async)",
    ))
}

/// Adapter for validator client using forward()
struct ValidatorClientAdapter {
    project_path: String,
}

#[async_trait::async_trait]
impl crate::scene_tool::validator::SceneValidatorClient for ValidatorClientAdapter {
    async fn validate_scene(&self, scene_path: &str) -> Result<serde_json::Value, String> {
        let registry = EditorRegistry::global();
        forward(
            registry,
            &self.project_path,
            "validate/scene",
            serde_json::json!({
                "scene_path": scene_path,
            }),
        )
        .await
        .map_err(|e| e.to_string())
    }

    async fn visual_summary(&self, scene_path: &str) -> Result<serde_json::Value, String> {
        let registry = EditorRegistry::global();
        forward(
            registry,
            &self.project_path,
            "visual/scene_summary",
            serde_json::json!({
                "scene_path": scene_path,
            }),
        )
        .await
        .map_err(|e| e.to_string())
    }

    async fn list_signals(&self, scene_path: &str) -> Result<serde_json::Value, String> {
        let registry = EditorRegistry::global();
        forward(
            registry,
            &self.project_path,
            "signal/list",
            serde_json::json!({
                "scene_path": scene_path,
            }),
        )
        .await
        .map_err(|e| e.to_string())
    }

    // P-M3: lectura real de propiedad vía node_query/get_prop.
    async fn get_prop(
        &self,
        scene_path: &str,
        node_path: &str,
        property: &str,
    ) -> Result<serde_json::Value, String> {
        let registry = EditorRegistry::global();
        forward(
            registry,
            &self.project_path,
            "node_query/get_prop",
            serde_json::json!({
                "scene_path": scene_path,
                "node_path": node_path,
                "property_name": property,
            }),
        )
        .await
        .map_err(|e| e.to_string())
    }
}

/// Build SceneContext from Godot query results
fn build_scene_context(
    scene_path: &str,
    root: &serde_json::Value,
    nodes_result: &serde_json::Value,
) -> crate::scene_tool::schemas::SceneContext {
    let mut nodes = Vec::new();

    // Parse nodes from node_query/get_children result
    if let Some(children) = nodes_result.get("children").and_then(|v| v.as_array()) {
        for child in children {
            if let Some(node_info) = parse_node_info(child) {
                nodes.push(node_info);
            }
        }
    }

    // Calculate bbox from nodes
    let mut bbox = crate::scene_tool::schemas::AABB::default();
    for node in &nodes {
        if let Some(pos) = &node.position {
            bbox.position.x = bbox.position.x.min(pos.x);
            bbox.position.y = bbox.position.y.min(pos.y);
            bbox.position.z = bbox.position.z.min(pos.z);
            bbox.size.x = bbox.size.x.max(pos.x);
            bbox.size.y = bbox.size.y.max(pos.y);
            bbox.size.z = bbox.size.z.max(pos.z);
        }
    }

    crate::scene_tool::schemas::SceneContext {
        scene_path: scene_path.to_string(),
        root_name: root
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Main")
            .to_string(),
        root_type: root
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("Node3D")
            .to_string(),
        workplane: crate::scene_tool::schemas::Workplane::XZ,
        workplane_offset: crate::scene_tool::schemas::Vector3::default(),
        bbox,
        nodes,
        resources: Vec::new(),
        scripts: Vec::new(),
        plan_schema: crate::scene_tool::schemas::generate_plan_schema(),
    }
}

// allow: Godot usa f32 para coords; JSON llega como f64 — la conversión es intencional.
#[allow(clippy::cast_possible_truncation)]
fn parse_node_info(value: &serde_json::Value) -> Option<crate::scene_tool::schemas::NodeInfo> {
    Some(crate::scene_tool::schemas::NodeInfo {
        path: value.get("path").and_then(|v| v.as_str())?.to_string(),
        name: value.get("name").and_then(|v| v.as_str())?.to_string(),
        node_type: value.get("type").and_then(|v| v.as_str())?.to_string(),
        parent: value
            .get("parent")
            .and_then(|v| v.as_str())
            .map(std::string::ToString::to_string),
        position: value.get("position").and_then(|v| {
            Some(crate::scene_tool::schemas::Vector3 {
                x: v.get("x").and_then(serde_json::Value::as_f64)? as f32,
                y: v.get("y").and_then(serde_json::Value::as_f64)? as f32,
                z: v.get("z").and_then(serde_json::Value::as_f64)? as f32,
            })
        }),
        script_path: value
            .get("script_path")
            .and_then(|v| v.as_str())
            .map(std::string::ToString::to_string),
        children: value
            .get("children")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| {
                        c.get("path")
                            .and_then(|p| p.as_str())
                            .map(std::string::ToString::to_string)
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    })
}

/// Crea un proyecto Godot completo en `project_path` (sin editor) y genera
/// automÃ¡ticamente una escena main (`res://main.tscn` por defecto) con su
/// root conectado a `run/main_scene`. Paridad con `project("create")` v3 +
/// configurabilidad profunda para el agente.
#[allow(clippy::too_many_arguments)]
// ============================================================
// VALIDATE
// ============================================================
#[tool(
    description = "Validación: scene|script|scripts|node|resource. scripts = bulk con el compilador del editor (reload) sobre todos los .gd del proyecto; mensajes en debug/output. tests = corre la suite headless (framework auto|gut|gdunit|script; dir = carpeta de tests) y devuelve conteos parseados del reporte (trampa exit-0 detectada). export = build headless de un preset (preset/output_path opcionales; error accionable si faltan templates)",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
async fn validate(
    action: String,
    project_path: Option<String>,
    scene_path: Option<String>,
    script_path: Option<String>,
    node_path: Option<String>,
    resource_path: Option<String>,
    dir: Option<String>,
    framework: Option<String>,
    preset: Option<String>,
    output_path: Option<String>,
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref()).await?;
    let registry = EditorRegistry::global();
    if action == "export" {
        let preset_c = preset.clone();
        let out_c = output_path.clone();
        let proj_owned = proj.clone();
        let run = tokio::task::spawn_blocking(move || {
            crate::launcher::run_export(&proj_owned, None, preset_c.as_deref(), out_c.as_deref())
        })
        .await
        .map_err(|e| ToolError::internal(format!("task join: {e}")))?;
        return Ok(serde_json::to_value(run).map_err(|e| ToolError::internal(e.to_string()))?);
    }
    if action == "tests" {
        let fw = framework.clone();
        let td = dir.clone();
        let sp = script_path.clone();
        let proj_owned = proj.clone();
        let run = tokio::task::spawn_blocking(move || {
            crate::launcher::run_project_tests(
                &proj_owned,
                None,
                fw.as_deref(),
                td.as_deref(),
                sp.as_deref(),
            )
        })
        .await
        .map_err(|e| ToolError::internal(format!("task join: {e}")))?;
        return Ok(serde_json::to_value(run).map_err(|e| ToolError::internal(e.to_string()))?);
    }
    let a = args(&[
        (
            "scene_path",
            scene_path
                .as_deref()
                .map(normalize_scene_path)
                .map(Value::String),
        ),
        ("script_path", script_path.map(Value::String)),
        ("node_path", node_path.map(Value::String)),
        ("resource_path", resource_path.map(Value::String)),
        ("dir", dir.map(Value::String)),
    ]);
    forward(registry, &proj, &format!("validate/{action}"), a).await
}

// ============================================================
// INSPECT + RUN_SCRIPT (superficie mínima worker-first, rediseño V2)
// ============================================================
// Núcleo del rediseño 2026-12-10: dos primitivas con schema pequeño y
// nombre auto-evidente, pensadas para Code Mode (descubiertas vía
// search({namespace:"heren"})). Reusan los handlers scene_script/* del
// plugin GDScript sin tocarlos. La poda de las tools dedicadas llega en
// la fase siguiente (requiere bump de versión mayor).

#[tool(
    description = "Vista READ-ONLY de una escena sin ejecutar código: árbol recursivo + coords (tier 1 por defecto) y agregados (huesos de skeletons, animaciones, materiales, luces, audio, cámaras). Usar ANTES de escribir un worker. PackedScene instanciadas opacas salvo expand_scene. No muta nada. target=runtime inspecciona el juego en vivo (sin scene_path).",
    read_only_hint = true,
    destructive_hint = false,
    idempotent_hint = true,
    open_world_hint = false
)]
#[allow(clippy::too_many_arguments)]
async fn inspect(
    project_path: Option<String>,
    scene_path: Option<String>,
    tier: Option<i64>,
    depth: Option<i64>,
    expand_scene: Option<Vec<String>>,
    target: Option<String>,
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref()).await?;
    let registry = EditorRegistry::global();
    let normalized_scene = scene_path
        .as_deref()
        .map(normalize_scene_path)
        .unwrap_or_default();
    if let Some(t) = target.as_deref() {
        if t == "runtime" {
            let a = args(&[
                ("tier", tier.map(|v| json!(v))),
                ("depth", depth.map(|v| json!(v))),
            ]);
            return forward_runtime(registry, &proj, "runtime/inspect", a).await;
        } else if t != "editor" {
            return Err(ToolError::invalid_params(format!(
                "unknown target: {t} (editor|runtime)"
            )));
        }
    }
    let expand_json =
        expand_scene.map(|v| Value::Array(v.into_iter().map(Value::String).collect()));
    let a = apply_scene_context(
        &proj,
        args(&[
            (
                "scene_path",
                (!normalized_scene.is_empty()).then(|| Value::String(normalized_scene.clone())),
            ),
            ("tier", tier.map(|v| json!(v))),
            ("depth", depth.map(|v| json!(v))),
            ("expand_scene", expand_json),
        ]),
    );
    forward(registry, &proj, "scene_script/inspect", a).await
}

#[tool(
    description = "Ejecuta un worker GDScript (@tool, extends RefCounted, func run(ctx)) contra la escena de forma TRANSACCIONAL: parse-check previo, snapshot+restore si falla, save solo si el worker marca ctx.mark_modified(). code (primera vez) o script_path (iterar parchando el archivo devuelto). Contrato: ran=false = el worker falló pero la escena quedó intacta. mode=inspect = read-only detached. target=runtime ejecuta el worker en el juego en curso (sin save ni transaccion).",
    read_only_hint = false,
    destructive_hint = true,
    open_world_hint = false
)]
#[allow(clippy::too_many_arguments)]
async fn run_script(
    project_path: Option<String>,
    scene_path: Option<String>,
    code: Option<String>,
    script_path: Option<String>,
    mode: Option<String>,
    save: Option<bool>,
    target: Option<String>,
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref()).await?;
    let registry = EditorRegistry::global();
    if let Some(t) = target.as_deref() {
        if t == "runtime" {
            let a = args(&[
                ("code", code.clone().map(Value::String)),
                ("script_path", script_path.clone().map(Value::String)),
            ]);
            return forward_runtime(registry, &proj, "runtime/run", a).await;
        } else if t != "editor" {
            return Err(ToolError::invalid_params(format!(
                "unknown target: {t} (editor|runtime)"
            )));
        }
    }
    let normalized_scene = scene_path
        .as_deref()
        .map(normalize_scene_path)
        .unwrap_or_default();
    let is_inspect = mode.as_deref() == Some("inspect");
    let a = apply_scene_context(
        &proj,
        args(&[
            (
                "scene_path",
                (!normalized_scene.is_empty()).then(|| Value::String(normalized_scene.clone())),
            ),
            ("code", code.map(Value::String)),
            ("script_path", script_path.map(Value::String)),
            ("mode", mode.map(Value::String)),
            ("save", save.map(Value::Bool)),
        ]),
    );
    if is_inspect {
        forward(registry, &proj, "scene_script/run", a).await
    } else {
        forward_mutating(registry, &proj, "scene_script/run", a, &normalized_scene).await
    }
}

// ============================================================
// FILESYSTEM (W4b §0.12 - EditorFileSystem: scan/status/import_errors/exists/import)
// ============================================================

#[tool(
    description = "EditorFileSystem: scan|status|import_errors|exists|import. scan fuerza un rescan y espera a is_scanning()=false (cierra el gap EFS en frío). status reporta is_scanning + file_count recursivo. import_errors lista archivos con errores de import (walk recursivo del EFS, max_items default 100). exists consulta FileAccess.file_exists para varios paths (mejor que ResourceLoader.exists para archivos sin .import). import reimporta un path puntual vía update_file(). timeouts en segundos.",
    read_only_hint = false,
    open_world_hint = false
)]
async fn filesystem(
    action: String,
    project_path: Option<String>,
    paths: Option<Vec<String>>,
    path: Option<String>,
    timeout_seconds: Option<f64>,
    max_items: Option<i64>,
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref()).await?;
    let registry = EditorRegistry::global();
    let a = args(&[
        ("paths", paths.map(|v| json!(v))),
        ("path", path.map(Value::String)),
        ("timeout_seconds", timeout_seconds.map(|v| json!(v))),
        ("max_items", max_items.map(|v| json!(v))),
    ]);
    forward(registry, &proj, &format!("filesystem/{action}"), a).await
}

// ============================================================
// HEALTH (reemplaza la antigua tool health simple y la tool session completa —
// sin lifecycle, Fennara-style)
// ============================================================
// (definida arriba; aquí solo el doc-link por contexto)

/// Punto de entrada del binario.
pub async fn run() -> Result<(), ServerError> {
    EditorRegistry::init_global();

    // Fase 1 (2026-09-03): state de planning vive en el plugin-registry
    // (HerenSceneRegistry en GDScript). El server NO mantiene SceneRegistry
    // propio — toda la orquestación es forward + pure-logic (coder/validator).
    // NOTA: ya NO escribimos discovery aquí (se hacía en CWD, no en project_path).
    // El discovery se escribe en ensure_editor_connected cuando hay project_path real.
    let _ = ws_port(); // inicializa el puerto (OnceLock)

    // WS plugin server: el EditorPlugin Godot conecta aquÃ­ (patrÃ³n gopeak).
    // Multi-sesiÃ³n (fix 2026-08-06): CADA heren-server de cada sesiÃ³n OpenCode
    // bindea su PROPIO puerto libre (ws_port cachea el mismo para session/open).
    // NO matamos otros heren-server â€” eso asesinaba servers de sesiones
    // hermanas a mitad de operaciÃ³n (MCP connection closed + AbortError).
    let port = ws_port();
    let ws_addr = format!("127.0.0.1:{port}");
    let ws_addr_clone = ws_addr.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::ws_plugin_server::run_ws_plugin_server(&ws_addr_clone).await {
            eprintln!("[heren-server] WS plugin server error: {e}");
            eprintln!(
                "[heren-server] CRÃTICO: WS server no disponible en {ws_addr_clone} â€” \
                 el editor no podrÃ¡ conectar; verifica que HEREN_WS_ADDR no estÃ© ocupado"
            );
        }
    });

    // MCP server por stdio (OpenCode). Este bloquea hasta que termine.
    let result = flojo_run_stdio(Heren::new()).await;

    // NOTA: NO limpiamos discovery aqui - se escribe por-project en
    // ensure_editor_connected. Archivos stale son inofensivos (PID muerto).
    result
}
#[cfg(test)]
mod tests {
    use super::*;

    /// 🐛 Regresión 2026-09-28: el margen de gracia del zombie.
    ///
    /// Un proyecto grande tarda más que EDITOR_CONNECT_TIMEOUT_MS en conectar
    /// (importa recursos, compila shaders). Antes, el siguiente tool call veía
    /// "proceso corriendo + sin conectar" y lo mataba de inmediato → bucle de
    /// kill+launch en cada tool call.
    #[test]
    fn offline_grace_counter_grows_and_resets() {
        let proj = "res://_test_zombie_grace";
        mark_editor_online(proj);
        assert_eq!(offline_for_ms(proj), 0, "recien visto debe ser 0");

        std::thread::sleep(std::time::Duration::from_millis(30));
        let second = offline_for_ms(proj);
        assert!(second >= 25, "debe crecer con el tiempo, dio {second}");

        // El editor conectó -> el margen se limpia.
        mark_editor_online(proj);
        assert_eq!(offline_for_ms(proj), 0, "tras conectar, reinicia");

        let _ = editor_offline_since().lock().unwrap().remove(proj);
    }

    /// 🐛 Regresión 2026-09-28: el server NO debe destruir trabajo sin guardar.
    ///
    /// close_editor hace taskkill. Si hay escenas dirty, matamos horas de
    /// trabajo del usuario. El propio código lo reconocía como deuda.
    #[tokio::test]
    async fn refuses_to_kill_editor_with_unsaved_work() {
        // Instancia LOCAL: `global()` exige init_global() (solo lo llama run()).
        let registry = EditorRegistry::new();
        let proj = "res://_test_dirty_guard";
        registry.clear_dirty(proj).await;

        assert!(
            ensure_no_unsaved_work(&registry, proj).await.is_ok(),
            "sin escenas dirty debe permitir el relanzamiento"
        );

        registry.mark_dirty(proj, "res://Player.tscn").await;
        registry.mark_dirty(proj, "res://Level.tscn").await;
        let err = ensure_no_unsaved_work(&registry, proj)
            .await
            .expect_err("con escenas dirty NO debe permitir matar el editor");
        assert!(
            err.contains("Player.tscn") && err.contains("Level.tscn"),
            "el error debe listar las escenas sucias: {err}"
        );
        assert!(
            err.contains("HEREN_FORCE_RELAUNCH"),
            "el error debe ofrecer el opt-in explicito: {err}"
        );

        registry.clear_dirty(proj).await;
    }

    /// El opt-in HEREN_FORCE_RELAUNCH debe venir apagado por defecto:
    /// perder trabajo del usuario nunca es el comportamiento implicito.
    #[test]
    fn force_relaunch_is_opt_in() {
        if std::env::var("HEREN_FORCE_RELAUNCH").is_err() {
            assert!(
                !force_relaunch_allowed(),
                "HEREN_FORCE_RELAUNCH debe requerir opt-in explicito"
            );
        }
    }
}
