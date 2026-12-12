//! Launcher del editor Godot — port del bridge Python v4 (archivado en `archive/v3`).
//!
//! Auto-launch en `session/open`: encuentra el ejecutable Godot, instala el
//! plugin v4 en el proyecto si falta, lo habilita en project.godot, y lanza
//! `godot --editor --path <proj>` con `HEREN_MCP_PORT` (el plugin conecta al
//! WS server por ese puerto). Reutiliza el editor ya abierto (Q3).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tracing::info;

/// Rutas Godot conocidas + candidatos (prioridad: env > PATH > dirs).
const GODOT_CANDIDATES: &[&str] = &[
    "Godot_v4.7.1-stable_win64_console.exe",
    "Godot_v4.7.1-stable_win64.exe",
    "Godot_v4.6.1-stable_win64_console.exe",
    "Godot_v4.6.1-stable_win64.exe",
    "Godot_v4.6-stable_win64_console.exe",
    "Godot_v4.6-stable_win64.exe",
];

const GODOT_DIRS: &[&str] = &[
    r"D:\Mis Juegos\Godot",
    r"C:\Program Files\Godot",
    r"C:\Program Files (x86)\Godot",
];

/// Ruta del plugin (source of truth: heren-mcp/addons/heren).
pub fn plugin_source() -> PathBuf {
    // Se pasa por env HEREN_PLUGIN_SOURCE o default conocido.
    std::env::var("HEREN_PLUGIN_SOURCE").map_or_else(
        |_| {
            // Fallback: resolver relativo a un par de dirs conocidos.
            let candidates = [
                "D:\\Mis Juegos\\GodotMCP\\heren-mcp\\addons\\heren",
                "D:\\Mis Juegos\\GodotMCP\\heren-mcp\\addons\\heren",
            ];
            candidates
                .iter()
                .map(PathBuf::from)
                .find(|p| p.join("plugin.cfg").exists())
                .unwrap_or_default()
        },
        PathBuf::from,
    )
}

/// Tupla de version comparable desde el nombre de fichero:
/// (major, minor, patch, stability_rank, stage_num); stable>rc>beta>alpha>dev.
fn parse_godot_version(file_name: &str) -> Option<(u64, u64, u64, u8, u64)> {
    let stem = file_name.strip_prefix("Godot_v")?;
    let ver_part = stem.split('_').next()?;
    let (nums, tag) = match ver_part.split_once('-') {
        Some((n, t)) => (n, t),
        None => (ver_part, ""),
    };
    let mut it = nums.split('.').map(|s| s.parse::<u64>());
    let major = it.next()?.ok()?;
    let minor = it.next().and_then(Result::ok).unwrap_or(0);
    let patch = it.next().and_then(Result::ok).unwrap_or(0);
    let (rank, stage_num) = godot_stability_rank(tag);
    Some((major, minor, patch, rank, stage_num))
}

fn godot_stability_rank(tag: &str) -> (u8, u64) {
    let t = tag.to_lowercase();
    for (prefix, rank) in [
        ("stable", 5u8),
        ("rc", 4),
        ("beta", 3),
        ("alpha", 2),
        ("dev", 1),
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return (rank, rest.parse().unwrap_or(0));
        }
    }
    if t.is_empty() { (5, 0) } else { (2, 0) }
}

/// Clave de ordenacion de un candidato: version parseada (0 si generico) y
/// preferencia por el binario sin consola a igual version.
fn godot_candidate_key(path: &Path) -> Option<(u64, u64, u64, u8, u64, bool)> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_lowercase();
    if !lower.starts_with("godot") || !lower.ends_with(".exe") {
        return None;
    }
    let ver = parse_godot_version(name).unwrap_or((0, 0, 0, 2, 0));
    Some((
        ver.0,
        ver.1,
        ver.2,
        ver.3,
        ver.4,
        !lower.contains("_console"),
    ))
}

/// El exe Godot mas nuevo dentro de un directorio (escanea nombres).
fn newest_godot_in_dir(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<((u64, u64, u64, u8, u64, bool), PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let Some(key) = godot_candidate_key(&path) else {
            continue;
        };
        if best.as_ref().is_none_or(|(bk, _)| key > *bk) {
            best = Some((key, path));
        }
    }
    best.map(|(_, p)| p)
}

/// Directorios de busqueda: override HEREN_GODOT_SEARCH_DIRS > conocidos.
fn godot_search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(extra) = std::env::var("HEREN_GODOT_SEARCH_DIRS") {
        dirs.extend(std::env::split_paths(&extra));
    }
    for d in GODOT_DIRS {
        dirs.push(PathBuf::from(d));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(Path::new(&local).join("Programs").join("Godot"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        dirs.push(Path::new(&profile).join("Downloads"));
        dirs.push(Path::new(&profile).join(".local").join("bin"));
    }
    dirs
}

/// Resuelve el ejecutable Godot: override explicito (env GODOT_EXE/GODOT_PATH)
/// manda; si no hay, la version MAS NUEVA encontrable en los dirs conocidos.
pub fn find_godot_executable() -> Option<String> {
    for env in ["GODOT_EXE", "GODOT_PATH"] {
        if let Ok(val) = std::env::var(env) {
            if Path::new(&val).exists() {
                return Some(val);
            }
        }
    }
    let mut best: Option<((u64, u64, u64, u8, u64, bool), PathBuf)> = None;
    for dir in godot_search_dirs() {
        if let Some(found) = newest_godot_in_dir(&dir) {
            if let Some(key) = godot_candidate_key(&found) {
                if best.as_ref().is_none_or(|(bk, _)| key > *bk) {
                    best = Some((key, found));
                }
            }
        }
    }
    if let Some((_, p)) = best {
        return Some(p.to_string_lossy().to_string());
    }
    // Fallback: PATH con los nombres historicos conocidos.
    if let Ok(paths) = std::env::var("PATH") {
        for dir in std::env::split_paths(&paths) {
            for cand in GODOT_CANDIDATES {
                let p = dir.join(cand);
                if p.exists() {
                    return Some(p.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

/// Copia addons/heren/ al proyecto SIEMPRE (reemplazo completo), aunque ya
/// esté instalado. El plugin SOURCE es la única verdad: cada llamada del
/// install tool / launch_editor sincroniza handlers ACTUALIZADOS. Decisión
/// del General (2026-08-04): NUNCA confiar en "ya está instalado" — el editor
/// puede llevar un plugin obsoleto que rompa la conexión en silencio.
/// Devuelve (instalado, msg).
/// Sincroniza el plugin source → proyecto de forma INCREMENTAL: copia solo
/// archivos que difieren (comparación por contenido) y borra huérfanos del
/// destino (archivos que ya no existen en source). Devuelve (cambió?, msg).
///
/// Antes (v4.3): borraba y recopiaba TODO addons/heren en cada llamada —
/// innecesario entre versiones. Ahora: si nada cambió, no toca disco.
pub fn ensure_plugin_installed(project_path: &str) -> (bool, String) {
    let src = plugin_source();
    if !src.join("plugin.cfg").exists() {
        return (false, "plugin source not found".into());
    }
    let dst = Path::new(project_path).join("addons").join("heren");
    if let Some(parent) = dst.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !dst.exists() {
        let _ = std::fs::create_dir_all(&dst);
    }

    let src_files = collect_files(&src);
    let mut changed = false;

    // 1. Copiar solo diffs. Fix 2026-08-08: los fallos de copy se REPORTAN en
    // el msg (antes `is_ok()` los tragaba en silencio → "plugin up-to-date"
    // falso con el proyecto roto: core nuevo + handlers viejos → SCRIPT ERROR
    // al cargar → editor crasheaba sin conectar).
    let mut copy_failures: Vec<String> = Vec::new();
    for rel in &src_files {
        let from = src.join(rel);
        let to = dst.join(rel);
        if let Some(p) = to.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if files_differ(&from, &to) {
            match std::fs::copy(&from, &to) {
                Ok(_) => changed = true,
                Err(e) => copy_failures.push(format!("{}: {e}", rel.display())),
            }
        }
    }

    // 2. Borrar huérfanos del destino (source es la única verdad).
    if prune_orphans(&dst, &src_files) {
        changed = true;
    }

    if !copy_failures.is_empty() {
        (
            changed,
            format!(
                "synced with {} COPY FAILURE(S) — plugin incompleto: {}",
                copy_failures.len(),
                copy_failures.join("; ")
            ),
        )
    } else if changed {
        (
            true,
            format!("synced {} file(s) from {}", src_files.len(), src.display()),
        )
    } else {
        (false, "plugin up-to-date (no changes)".into())
    }
}

/// ¿Es un artefacto que genera Godot y que el sync NO debe tocar?
///
/// Godot 4.4+ escribe un sidecar `<archivo>.uid` junto a cada script y
/// resource al importar el proyecto. Es de la Toolchain, se regenera solo en
/// CADA proyecto, y su UID es específico del proyecto. El plugin NO lo
/// distribuye ni lo borra.
///
/// 🐛 Si el sync lo trata como "contenido nuestro" (o como huérfano a
/// limpiar) devuelve `changed=true` en cada llamada, y `ensure_editor_connected`
/// responde matando y relanzando el editor — en bucle, en cada tool call.
fn is_godot_generated(rel: &Path) -> bool {
    rel.extension().is_some_and(|e| e == "uid")
}

/// Lista de archivos relativos bajo `dir` (recursivo), EXCLUYENDO los
/// artefactos que genera Godot (`.uid`).
/// FIX 2026-08-08 (bug raíz del sync roto): la recursión perdía el prefijo de
/// subdirectorio — `collect_files(&p)` hacía `strip_prefix(p)` en vez de
/// `strip_prefix(root)` → `handlers/a.gd` salía como `a.gd` → el sync copiaba
/// contra `src/a.gd` (inexistente) → copy fallaba silencioso → los handlers
/// NUNCA se actualizaban → core nuevo + handlers viejos → SCRIPT ERROR al
/// cargar → editor crasheaba. Ahora `walk` pasa el ROOT original siempre.
fn collect_files(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(root, &p, out);
                } else {
                    let rel = p.strip_prefix(root).unwrap_or(&p).to_path_buf();
                    if !is_godot_generated(&rel) {
                        out.push(rel);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// Borra del destino los archivos que no están en `src_files` (el source es la
/// única verdad). Devuelve `true` si borró algo.
///
/// 🐛 Antes solo miraba el TOP-LEVEL del destino: un handler eliminado del
/// source (ej. al archivar) se quedaba para siempre en el proyecto del
/// usuario, y Godot lo seguía compilando. Ahora es recursivo como
/// `collect_files`.
///
/// Los `.uid` de Godot se respetan (ver `is_godot_generated`).
fn prune_orphans(dst: &Path, src_files: &[PathBuf]) -> bool {
    fn walk(root: &Path, dir: &Path, src_files: &[PathBuf], changed: &mut bool) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(root, &p, src_files, changed);
            } else {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_path_buf();
                if is_godot_generated(&rel) {
                    continue; // de Godot, no lo tocamos
                }
                if !src_files.contains(&rel) {
                    if std::fs::remove_file(&p).is_ok() {
                        *changed = true;
                    }
                }
            }
        }
    }
    let mut changed = false;
    walk(dst, dst, src_files, &mut changed);
    changed
}

/// ¿Difieren dos archivos? Comparación por contenido (si falla lectura → true).
fn files_differ(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(va), Ok(vb)) => va != vb,
        _ => true,
    }
}

/// Lee la versión del plugin instalado en un proyecto (addons/heren/plugin.cfg).
pub fn read_plugin_version(project_path: &str) -> Option<String> {
    read_cfg_version(
        &Path::new(project_path)
            .join("addons")
            .join("heren")
            .join("plugin.cfg"),
    )
}

/// Lee la versión del plugin source (heren-mcp/addons/heren).
pub fn source_plugin_version() -> Option<String> {
    read_cfg_version(&plugin_source().join("plugin.cfg"))
}

fn read_cfg_version(cfg_path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(cfg_path).ok()?;
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("version=") {
            let v = v.trim().trim_matches('"').trim();
            return Some(v.to_string());
        }
    }
    None
}

/// Añade [editor_plugins] enabled=PackedStringArray(...) a project.godot.
/// IDEMPOTENTE y NORMALIZADORA: reemplaza CUALQUIER línea `enabled=` dentro de
/// la sección [editor_plugins] (vacía `PackedStringArray()`, nombre desnudo
/// `"heren"`, ruta vieja, o duplicadas) por la única línea canónica con la ruta
/// completa. Solo escribe disco si el contenido cambió; verifica post-escritura.
///
/// Sin normalización: un editor vivo que guarde project.godot al salir (or un
/// estado previo `enabled=PackedStringArray()`) dejaría el plugin deshabilitado
/// en silencio, y las líneas duplicadas rompen el parseo de Godot.
///
/// Contrato de retorno (fix 2026-08-08 — bug crítico de auto-launch):
///   - `Ok(true)`  = se escribió (se normalizó/habilitó).
///   - `Ok(false)` = ya estaba correcto (idempotente, NO es un fallo).
///   - `Err(e)`    = fallo REAL (archivo inexistente/ilegible/no escribible).
///
/// Antes devolvía `bool` y `launch_editor` trataba el `false` idempotente como
/// error → con project.godot YA canónico (lo normal tras un editor que guarda),
/// session/open decía "enable_plugin_in_project failed" y NUNCA lanzaba Godot.
/// El workaround empírico era escribir `enabled=PackedStringArray("heren")`
/// para forzar una reescritura → true → lanzar. Ese misterio queda resuelto.
pub fn enable_plugin_in_project(project_path: &str) -> Result<bool, String> {
    let pg = Path::new(project_path).join("project.godot");
    if !pg.exists() {
        return Err(format!("project.godot not found: {}", pg.display()));
    }
    let text = match std::fs::read_to_string(&pg) {
        Ok(t) => t,
        Err(e) => return Err(format!("cannot read project.godot: {e}")),
    };
    let plugin_line = "enabled=PackedStringArray(\"res://addons/heren/plugin.cfg\")";

    let mut out = String::new();
    let mut in_section = false;
    let mut enabled_written = false;
    let mut section_present = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            // Cambio de sección: si acabamos de salir de [editor_plugins] y aún
            // no escribimos enabled, insertarlo aquí (caso: sección vacía).
            if in_section && !enabled_written {
                out.push_str(plugin_line);
                out.push('\n');
                enabled_written = true;
            }
            in_section = trimmed == "[editor_plugins]";
            if in_section {
                section_present = true;
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if in_section && trimmed.starts_with("enabled=") {
            if !enabled_written {
                out.push_str(plugin_line);
                out.push('\n');
                enabled_written = true;
            }
            // Líneas `enabled=` duplicadas se descartan (solo la primera vale).
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }

    // Cierre de sección al final del archivo (o sección inexistente).
    if !enabled_written {
        if !section_present {
            out.push_str("\n[editor_plugins]\n");
        }
        out.push_str(plugin_line);
        out.push('\n');
    }

    // Solo escribir si cambió (no tocar disco innecesariamente).
    if out == text {
        return Ok(false); // ya canónico — éxito idempotente, NO un fallo
    }
    if let Err(e) = std::fs::write(&pg, out) {
        return Err(format!("cannot write project.godot: {e}"));
    }

    // Verificación post-escritura: exactamente 1 línea enabled= con la canónica.
    if let Ok(verify) = std::fs::read_to_string(&pg) {
        let count = verify
            .lines()
            .filter(|l| l.trim().starts_with("enabled="))
            .count();
        let canonical_present = verify.lines().any(|l| l.trim() == plugin_line);
        if canonical_present && count == 1 {
            return Ok(true);
        }
        return Err(format!(
            "post-write verification failed: canonical={canonical_present}, enabled_lines={count}"
        ));
    }
    Err("post-write verification failed: cannot re-read project.godot".into())
}

/// PIDs de procesos Godot editor corriendo para el proyecto (WMI en Windows).
pub fn godot_processes_for(project_path: &str) -> Vec<u32> {
    godot_processes_detailed(project_path)
        .into_iter()
        .map(|(pid, _)| pid)
        .collect()
}

/// Procesos Godot editor del proyecto con su CommandLine (diagnóstico).
///
/// Windows: CIM (PowerShell) → tasklist → wmic. wmic está ELIMINADO en
/// Windows 11 24H2+ (deprecado desde 10 21H1) — en máquinas modernas el
/// comando falla silencioso → editor no detectado (bug real 2026-08-15).
/// CIM (`Get-CimInstance Win32_Process`) es el reemplazo oficial de Microsoft.
pub fn godot_processes_detailed(project_path: &str) -> Vec<(u32, String)> {
    let proj_norm = normalize_cmd_path(project_path);
    #[cfg(windows)]
    {
        godot_processes_windows(&proj_norm)
    }
    #[cfg(not(windows))]
    {
        let mut procs = Vec::new();
        let out = Command::new("pgrep")
            .args(["-f", &format!("--editor.*{proj_norm}")])
            .output();
        if let Ok(out) = out {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Ok(pid) = line.trim().parse::<u32>() {
                    procs.push((pid, format!("pgrep pid {pid}")));
                }
            }
        }
        procs
    }
}

/// Detección Windows: CIM (definitivo si funciona) → tasklist (heurístico
/// 1 solo Godot) → wmic (sistemas viejos).
#[cfg(windows)]
fn godot_processes_windows(proj_norm: &str) -> Vec<(u32, String)> {
    if let Some(procs) = godot_processes_cim(proj_norm) {
        // CIM funcionó (aunque vacío) → resultado definitivo: si no hay Godot
        // del proyecto, no lo hay (no arriesgar matar el editor de OTRO
        // proyecto con el heurístico de tasklist).
        procs
    } else {
        // CIM no disponible (sin PowerShell) → tasklist; si hay EXACTAMENTE
        // 1 Godot corriendo, asumir que es el proyecto (tasklist no da
        // CommandLine, solo Window Title — no se puede filtrar por path).
        // Si hay varios, no distinguir → wmic.
        if let Some(procs) = godot_processes_tasklist() {
            if procs.len() == 1 {
                return procs;
            }
        }
        godot_processes_wmic(proj_norm)
    }
}

/// CIM (PowerShell `Get-CimInstance Win32_Process`) — reemplazo oficial de
/// wmic, no deprecado, CommandLine completo. `None` = comando no disponible.
#[cfg(windows)]
fn godot_processes_cim(proj_norm: &str) -> Option<Vec<(u32, String)>> {
    let script = "Get-CimInstance Win32_Process | Where-Object { $_.Name -like '*Godot*' } | Select-Object ProcessId, CommandLine | ConvertTo-Csv -NoTypeInformation";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse_cim_output(&decode_win_output(&out.stdout), proj_norm))
}

/// tasklist /v /fo csv — nativo, sin PowerShell. NO da CommandLine (solo
/// Window Title), así que no se puede filtrar por proyecto: devuelve PIDs de
/// Godot con cmdline vacío. `None` = comando no disponible.
#[cfg(windows)]
fn godot_processes_tasklist() -> Option<Vec<(u32, String)>> {
    let out = Command::new("tasklist")
        .args(["/v", "/fo", "csv"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse_tasklist_output(&decode_win_output(&out.stdout)))
}

/// wmic — deprecado (10 21H1) y ELIMINADO en Win11 24H2+. Solo sistemas viejos
/// donde PowerShell no esté disponible.
#[cfg(windows)]
fn godot_processes_wmic(proj_norm: &str) -> Vec<(u32, String)> {
    let out = Command::new("wmic")
        .args([
            "process",
            "where",
            "Name like '%Godot%'",
            "get",
            "ProcessId,CommandLine",
            "/format:csv",
        ])
        .output();
    if let Ok(out) = out {
        parse_wmic_output(&String::from_utf8_lossy(&out.stdout), proj_norm)
    } else {
        Vec::new()
    }
}

/// ¿La CommandLine corresponde a un editor Godot del proyecto?
/// Acepta `--editor`, `--path` o `project.godot` (doble clic) en la cmdline;
/// normaliza backslashes→`/` (cmdlines reales de Windows usan `D:\proj`).
fn is_editor_cmdline_for(cmd: &str, proj_norm: &str) -> bool {
    let cmd = cmd.to_lowercase().replace('\\', "/");
    if !cmd.contains("--editor") && !cmd.contains("--path") && !cmd.contains("project.godot") {
        return false;
    }
    cmd.contains(proj_norm)
}

/// Parsea el CSV de CIM: header `"ProcessId","CommandLine"`, líneas
/// `"1234","D:\...\Godot.exe --editor --path D:/proj"`. Respeta comillas
/// dobles ("" = escape) — la CommandLine puede contener comas.
fn parse_cim_output(stdout: &str, proj_norm: &str) -> Vec<(u32, String)> {
    let mut procs = Vec::new();
    for line in stdout.lines().skip(1) {
        let fields = parse_csv_line(line);
        if fields.len() < 2 {
            continue;
        }
        let cmd = fields[1].trim();
        if !is_editor_cmdline_for(cmd, proj_norm) {
            continue;
        }
        if let Ok(pid) = fields[0].trim().parse::<u32>() {
            procs.push((pid, cmd.to_string()));
        }
    }
    procs
}

/// Parsea el CSV de wmic: `Node,CommandLine,ProcessId` →
/// parts[0]=Node, parts[1]=CommandLine, parts[2]=ProcessId.
fn parse_wmic_output(stdout: &str, proj_norm: &str) -> Vec<(u32, String)> {
    let mut procs = Vec::new();
    for line in stdout.lines().skip(1) {
        let parts: Vec<&str> = line.splitn(3, ',').collect();
        if parts.len() < 3 {
            continue;
        }
        let cmd = parts[1].trim();
        if !is_editor_cmdline_for(cmd, proj_norm) {
            continue;
        }
        if let Ok(pid) = parts[2].trim().parse::<u32>() {
            procs.push((pid, cmd.to_string()));
        }
    }
    procs
}

/// Parsea el CSV de tasklist: header `"Image Name","PID",...` → PIDs de Godot
/// (cmdline vacío — tasklist no la expone).
fn parse_tasklist_output(stdout: &str) -> Vec<(u32, String)> {
    let mut procs = Vec::new();
    for line in stdout.lines().skip(1) {
        let fields = parse_csv_line(line);
        if fields.len() < 2 {
            continue;
        }
        if !fields[0].to_lowercase().contains("godot") {
            continue;
        }
        if let Ok(pid) = fields[1].trim().parse::<u32>() {
            procs.push((pid, String::new()));
        }
    }
    procs
}

/// Parsea una línea CSV respetando comillas dobles ("" = comilla literal).
/// Devuelve los campos SIN las comillas envolventes.
fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// Decodifica output de consola Windows: UTF-8 normal o UTF-16LE con BOM
/// (PowerShell a veces emite UTF-16 al redirigir).
fn decode_win_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

/// ¿Hay editor Godot corriendo para el proyecto?
pub fn is_editor_running(project_path: &str) -> bool {
    !godot_processes_for(project_path).is_empty()
}

/// Resultado estructurado de `launch_editor` — el server lo expone al agente
/// para que sepa si el plugin está al día o necesita recargar.
pub struct LaunchOutcome {
    pub launched: bool,
    pub msg: String,
    /// ¿El plugin cambió en disco (source vs proyecto) durante este launch?
    pub plugin_changed: bool,
    /// Versión del plugin source (server).
    pub source_version: Option<String>,
    /// Versión del plugin instalado en el proyecto (disco).
    pub installed_version: Option<String>,
}

/// Lanza el editor Godot con el plugin para el proyecto.
///
/// Política "plugin siempre encendido + actualización inteligente":
/// 1. Si un editor del proyecto está CONECTADO al WS y el plugin NO cambió →
///    reutilizarlo, cero trabajo (no relanza).
/// 2. Si está conectado pero el plugin SÍ cambió → NO relanzar (rompería el
///    flujo en marcha): avisar al agente vía `plugin_changed` que ejecute
///    `session/reopen` para recargar el plugin nuevo.
/// 3. Editor zombie (proceso sin conectar) → matarlo PRIMERO, luego escribir
///    plugin+enable (sin editor vivo que pise project.godot) y relanzar limpio.
///
/// El enable solo se escribe en el camino de relanzamiento, nunca sobre un
/// editor vivo — elimina el lost-update de `[editor_plugins]`.
pub fn launch_editor(
    project_path: &str,
    port: u16,
    godot_path: Option<&str>,
    editor_connected: bool,
) -> LaunchOutcome {
    let godot = match godot_path {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ => find_godot_executable(),
    };
    let Some(godot) = godot else {
        return LaunchOutcome {
            launched: false,
            msg: "no Godot executable found (set GODOT_EXE)".into(),
            plugin_changed: false,
            source_version: source_plugin_version(),
            installed_version: read_plugin_version(project_path),
        };
    };
    if !Path::new(project_path).exists() {
        return LaunchOutcome {
            launched: false,
            msg: format!("project not found: {project_path}"),
            plugin_changed: false,
            source_version: source_plugin_version(),
            installed_version: read_plugin_version(project_path),
        };
    }

    // Sincronizar plugin (incremental): solo diffs, sin reinstalación total.
    let (plugin_changed, sync_msg) = ensure_plugin_installed(project_path);
    let source_version = source_plugin_version();
    let installed_version = read_plugin_version(project_path);

    // Editor ya conectado → reutilizar. Si el plugin cambió, el server lo
    // recarga automáticamente (auto-reload en ensure_editor_connected). Aquí
    // solo reportamos estado para diagnóstico.
    if editor_connected {
        let msg = if plugin_changed {
            format!(
                "editor already running (connected); plugin newly synced on disk \
                 (v{installed} -> v{source}). Auto-reload will restart the editor on \
                 the next tool call (Godot can't hot-reload plugins — issue #11612).",
                installed = installed_version.as_deref().unwrap_or("?"),
                source = source_version.as_deref().unwrap_or("?"),
            )
        } else {
            format!(
                "editor already running (connected); plugin up-to-date v{} ({sync_msg})",
                source_version.as_deref().unwrap_or("?"),
            )
        };
        return LaunchOutcome {
            launched: false,
            msg,
            plugin_changed,
            source_version,
            installed_version,
        };
    }

    // ¿Proceso zombie (corriendo pero sin conectar)? Matarlo ANTES de escribir
    // project.godot — así ningún editor vivo puede pisar el enable.
    if is_editor_running(project_path) {
        info!(
            project_path,
            "editor running but NOT connected; killing zombie before writing plugin config"
        );
        close_editor(project_path);
        std::thread::sleep(std::time::Duration::from_millis(
            crate::constants::EDITOR_KILL_WAIT_MS,
        ));
    }

    // Escribir enable SOLO ahora (editor muerto o inexistente).
    // Ok(false) = ya estaba canónico (éxito idempotente); Err = fallo REAL.
    if let Err(e) = enable_plugin_in_project(project_path) {
        return LaunchOutcome {
            launched: false,
            msg: format!("no editor launched: enable_plugin_in_project failed: {e}"),
            plugin_changed,
            source_version,
            installed_version,
        };
    }
    write_last_project(project_path);
    info!(godot = %godot, project_path, "launching Godot editor");
    let mut cmd = Command::new(&godot);
    cmd.arg("--editor").arg("--path").arg(project_path);
    if matches!(
        std::env::var("HEREN_HEADLESS").as_deref(),
        Ok("1") | Ok("true") | Ok("TRUE")
    ) {
        cmd.arg("--headless"); // CI/sin ventana: el plugin corre igual (captura dara error accionable) (o(###o))
    }
    cmd.env("HEREN_MCP_PORT", port.to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.spawn() {
        Ok(_) => LaunchOutcome {
            launched: true,
            msg: format!("launched (plugin synced: {sync_msg})"),
            plugin_changed,
            source_version,
            installed_version,
        },
        Err(e) => LaunchOutcome {
            launched: false,
            msg: format!("launch failed: {e}"),
            plugin_changed,
            source_version,
            installed_version,
        },
    }
}

/// Lanza un SEGUNDO editor VISIBLE para el agente sobre el MISMO project_path
/// (Fase S — agente visible con lock). No usa clon; dos Godot pueden abrir el
/// mismo proyecto (solo spam "files newer on disk", no lock duro). El
/// agente recibe `role=agent:<id>` via --heren-agent y conecta al mismo WS
/// server pero con clave compuesta project_path|role en el registry.
pub fn launch_agent_editor(
    project_path: &str,
    agent_id: &str,
    port: u16,
    godot_path: Option<&str>,
) -> LaunchOutcome {
    let godot = match godot_path {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ => find_godot_executable(),
    };
    let Some(godot) = godot else {
        return LaunchOutcome {
            launched: false,
            msg: "no Godot executable found (set GODOT_EXE)".into(),
            plugin_changed: false,
            source_version: source_plugin_version(),
            installed_version: read_plugin_version(project_path),
        };
    };
    if !Path::new(project_path).exists() {
        return LaunchOutcome {
            launched: false,
            msg: format!("project not found: {project_path}"),
            plugin_changed: false,
            source_version: source_plugin_version(),
            installed_version: read_plugin_version(project_path),
        };
    }
    // Sincronizar plugin igualmente (asegura que el agente tenga el último código).
    let (plugin_changed, sync_msg) = ensure_plugin_installed(project_path);
    let source_version = source_plugin_version();
    let installed_version = read_plugin_version(project_path);
    // No matar el editor del usuario; el agente es una ventana extra.
    // El puerto WS es el mismo (el server ya escucha en ese puerto y acepta
    // múltiples clientes con distinto role).
    info!(godot = %godot, project_path, agent_id = %agent_id, "launching agent editor (visible)");
    let mut cmd = Command::new(&godot);
    cmd.arg("--editor").arg("--path").arg(project_path);
    // Args tras "--" van a OS.get_cmdline_user_args() y el plugin los lee para role.
    cmd.arg("--")
        .arg(format!("--heren-agent={agent_id}"))
        .arg(format!("--heren-port={port}"));
    cmd.env("HEREN_MCP_PORT", port.to_string());
    // VISIBLE: sin CREATE_NO_WINDOW para que el usuario vea al agente trabajar.
    match cmd.spawn() {
        Ok(_) => LaunchOutcome {
            launched: true,
            msg: format!("launched (plugin synced: {sync_msg})"),
            plugin_changed,
            source_version,
            installed_version,
        },
        Err(e) => LaunchOutcome {
            launched: false,
            msg: format!("launch failed: {e}"),
            plugin_changed,
            source_version,
            installed_version,
        },
    }
}

/// Cierra el editor Godot del proyecto (taskkill).
pub fn close_editor(project_path: &str) -> bool {
    let pids = godot_processes_for(project_path);
    if pids.is_empty() {
        return false;
    }
    for pid in pids {
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &pid.to_string()])
                .output();
        }
        #[cfg(not(windows))]
        {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).output();
        }
    }
    true
}

/// Estado de un archivo del plugin instalado vs source (diagnóstico).
#[derive(Serialize, Clone, Debug)]
pub struct PluginFileStatus {
    pub rel: String,
    /// ok | stale (difiere) | missing | orphan (solo en proyecto)
    pub status: String,
    pub source_size: u64,
    pub installed_size: Option<u64>,
}

/// Compara source vs plugin instalado en el proyecto, archivo por archivo.
/// El Debugger Unificado usa esto: "plugin up-to-date" falso era la causa de
/// plugins a medias (core nuevo + handlers viejos → SCRIPT ERROR al cargar).
pub fn plugin_integrity(project_path: &str) -> Vec<PluginFileStatus> {
    let src = plugin_source();
    let dst = Path::new(project_path).join("addons").join("heren");
    let mut out = Vec::new();
    if !src.join("plugin.cfg").exists() {
        return out;
    }
    let src_files = collect_files(&src);
    for rel in &src_files {
        let from = src.join(rel);
        let to = dst.join(rel);
        let (status, installed_size) = if !to.exists() {
            ("missing".to_string(), None)
        } else if files_differ(&from, &to) {
            (
                "stale".to_string(),
                std::fs::metadata(&to).ok().map(|m| m.len()),
            )
        } else {
            (
                "ok".to_string(),
                std::fs::metadata(&to).ok().map(|m| m.len()),
            )
        };
        out.push(PluginFileStatus {
            rel: rel.to_string_lossy().replace('\\', "/"),
            status,
            source_size: std::fs::metadata(&from).map(|m| m.len()).unwrap_or(0),
            installed_size,
        });
    }
    // Huérfanos: en el proyecto pero no en source (ej: .uid). Recursivo —
    // antes `read_dir` solo miraba el nivel 1 y se perdía handlers/*.uid.
    for rel in collect_files(&dst) {
        if !src_files.contains(&rel) {
            let p = dst.join(&rel);
            out.push(PluginFileStatus {
                rel: rel.to_string_lossy().replace('\\', "/"),
                status: "orphan".to_string(),
                source_size: 0,
                installed_size: std::fs::metadata(&p).ok().map(|m| m.len()),
            });
        }
    }
    out
}

/// Resultado de la validación del grafo del plugin (carga real en Godot).
#[derive(Serialize, Clone)]
pub struct GraphValidation {
    pub ok: bool,
    pub errors: Vec<String>,
    pub output_tail: String,
}

/// Valida que el plugin del proyecto cargue SIN errores en Godot headless:
/// copia addons/heren a un sandbox temp (proyecto mínimo con el plugin
/// habilitado) y ejecuta `godot --headless --editor --quit-after 3`,
/// capturando SCRIPT ERROR / Parse Error del output.
///
/// El sandbox evita tocar el proyecto real y el lock de .godot del editor.
/// Detecta lo que `--check-only` individual NO ve (grafo completo, inferencia
/// de tipos, métodos inexistentes — ej: set_debugger_plugin en handlers viejos).
pub fn validate_plugin_graph(project_path: &str, godot_path: Option<&str>) -> GraphValidation {
    let godot = match godot_path {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => match find_godot_executable() {
            Some(g) => g,
            None => {
                return GraphValidation {
                    ok: false,
                    errors: vec!["no Godot executable found".into()],
                    output_tail: String::new(),
                };
            }
        },
    };
    // Sandbox temp con el plugin del proyecto (lo que el editor REAL cargaría).
    let sandbox = std::env::temp_dir().join(format!("heren_graph_check_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&sandbox);
    let _ = std::fs::create_dir_all(&sandbox);
    let dst_addon = sandbox.join("addons").join("heren");
    let src_addon = Path::new(project_path).join("addons").join("heren");
    for rel in collect_files(&src_addon) {
        let from = src_addon.join(&rel);
        let to = dst_addon.join(&rel);
        if let Some(p) = to.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::copy(&from, &to);
    }
    let project_godot = "config_version=5\n\n[application]\nconfig/name=\"heren_graph_check\"\n\n[editor_plugins]\nenabled=PackedStringArray(\"res://addons/heren/plugin.cfg\")\n";
    let _ = std::fs::write(sandbox.join("project.godot"), project_godot);

    let output = Command::new(&godot)
        .arg("--headless")
        .arg("--editor")
        .arg("--path")
        .arg(&sandbox)
        .arg("--quit-after")
        .arg("3")
        .output();

    let _ = std::fs::remove_dir_all(&sandbox); // limpiar SIEMPRE

    match output {
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let errors: Vec<String> = text
                .lines()
                .filter(|l| {
                    l.contains("SCRIPT ERROR")
                        || l.contains("Parse Error")
                        || l.contains("Invalid call")
                        || l.contains("Nonexistent function")
                        || l.contains("Cannot infer")
                })
                .map(|l| l.trim().to_string())
                .collect();
            let tail: Vec<String> = text
                .lines()
                .rev()
                .take(10)
                .map(std::string::ToString::to_string)
                .collect();
            GraphValidation {
                ok: errors.is_empty(),
                errors,
                output_tail: tail.join("\n"),
            }
        }
        Err(e) => GraphValidation {
            ok: false,
            errors: vec![format!("godot run failed: {e}")],
            output_tail: String::new(),
        },
    }
}

/// Ruta del archivo de sesión (.heren/session.json).
pub fn session_file(project_path: &str) -> PathBuf {
    Path::new(project_path).join(".heren").join("session.json")
}

/// Lee last_project (1 clave, ADR-004).
pub fn read_last_project(project_path: &str) -> Option<String> {
    let f = session_file(project_path);
    let text = std::fs::read_to_string(f).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("last_project")
        .and_then(|p| p.as_str())
        .map(std::string::ToString::to_string)
}

/// Escribe last_project (1 clave, ADR-004).
pub fn write_last_project(project_path: &str) {
    let f = session_file(project_path);
    if let Some(parent) = f.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let v = serde_json::json!({ "last_project": normalize_cmd_path(project_path) });
    let _ = std::fs::write(f, serde_json::to_string_pretty(&v).unwrap_or_default());
}

/// Normaliza una ruta para comparar en cmdline (forward slashes, sin trailing).
fn normalize_cmd_path(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Resultado de correr la suite del proyecto (GUT / gdUnit4 / runner script).
#[derive(Serialize, Clone)]
pub struct ProjectTestRun {
    pub ok: bool,
    pub framework: String,
    pub tests: i64,
    pub passed: i64,
    pub failures: i64,
    pub errors: i64,
    pub skipped: i64,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub import_ran: bool,
    pub report_path: Option<String>,
    pub output_tail: String,
    pub error: Option<String>,
}

fn tail_text(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars {
        return s.to_string();
    }
    s.chars().skip(total - max_chars).collect()
}

fn run_command_capture(exe: &str, args: &[&str]) -> (Option<i32>, String) {
    match std::process::Command::new(exe).args(args).output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.code(), text)
        }
        Err(e) => (None, format!("spawn_failed: {e}")),
    }
}

fn xml_attr_i64(tag: &str, attr: &str) -> i64 {
    let needle = format!("{attr}=\"");
    let Some(start) = tag.find(&needle) else {
        return 0;
    };
    let rest = &tag[start + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

/// Conteos JUnit (tests, failures, errors, skipped) del primer tag
/// testsuite(s): la fuente de verdad (GUT sale con exit 0 aunque no corra
/// ningun test; gdUnit4 igual - la trampa clasica de CI).
fn parse_junit_counts(xml: &str) -> Option<(i64, i64, i64, i64)> {
    let start = xml.find("<testsuite")?;
    let end = xml[start..].find('>')? + start;
    let tag = &xml[start..=end];
    Some((
        xml_attr_i64(tag, "tests"),
        xml_attr_i64(tag, "failures"),
        xml_attr_i64(tag, "errors"),
        xml_attr_i64(tag, "skipped"),
    ))
}

fn num_before_keyword(haystack_lower: &str, keyword: &str) -> Option<i64> {
    let idx = haystack_lower.find(keyword)?;
    let before = &haystack_lower[..idx];
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.chars().rev().collect::<String>().parse().ok()
}

/// Parsea lineas tipo "RESULT: 3 passed, 1 failed" (convencion runner script).
fn parse_script_result(output: &str) -> Option<(i64, i64)> {
    for line in output.lines() {
        let lower = line.to_lowercase();
        if lower.contains("passed") && lower.contains("failed") {
            let passed = num_before_keyword(&lower, " passed")?;
            let failed = num_before_keyword(&lower, " failed")?;
            return Some((passed, failed));
        }
    }
    None
}

fn find_gdunit_results(proj: &Path) -> Option<PathBuf> {
    let reports = proj.join("reports");
    if !reports.exists() {
        return None;
    }
    let mut stack = vec![reports];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()?.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().is_some_and(|n| n == "results.xml") {
                return Some(p);
            }
        }
    }
    None
}

/// Corre la suite del proyecto headless y devuelve conteos fiables.
/// Orden: override framework > GUT (addons/gut) > gdUnit4 > runner script
/// (script_path > tests/run_tests.gd > run_tests.gd). Si falta .godot
/// (clon fresco), importa primero o las clases serian desconocidas.
#[allow(clippy::too_many_arguments)]
pub fn run_project_tests(
    project_path: &str,
    godot_path: Option<&str>,
    framework: Option<&str>,
    test_dir: Option<&str>,
    script_path: Option<&str>,
) -> ProjectTestRun {
    let started = std::time::Instant::now();
    let mut run = ProjectTestRun {
        ok: false,
        framework: String::new(),
        tests: 0,
        passed: 0,
        failures: 0,
        errors: 0,
        skipped: 0,
        exit_code: None,
        duration_ms: 0,
        import_ran: false,
        report_path: None,
        output_tail: String::new(),
        error: None,
    };
    let godot = match godot_path {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => match find_godot_executable() {
            Some(g) => g,
            None => {
                run.error =
                    Some("no_godot: no se encontro ejecutable Godot (set GODOT_EXE)".into());
                run.duration_ms = started.elapsed().as_millis();
                return run;
            }
        },
    };
    let proj = Path::new(project_path);
    let mut combined = String::new();
    if !proj.join(".godot").exists() {
        run.import_ran = true;
        let (_, out) =
            run_command_capture(&godot, &["--headless", "--path", project_path, "--import"]);
        combined.push_str(&tail_text(&out, 800));
        combined.push_str("\n--- import ----\n");
    }
    let fw = framework.unwrap_or("auto").to_lowercase();
    let gut_script = proj.join("addons/gut/gut_cmdln.gd");
    let gdunit_script = proj.join("addons/gdUnit4/bin/GdUnitCmdTool.gd");
    let chosen: &str = if fw == "gut" || fw == "gdunit" || fw == "script" {
        fw.as_str()
    } else if gut_script.exists() {
        "gut"
    } else if gdunit_script.exists() {
        "gdunit"
    } else {
        "script"
    };
    run.framework = chosen.to_string();
    let dir_res: String = match test_dir {
        Some(d) if !d.is_empty() => {
            if d.starts_with("res://") {
                d.to_string()
            } else {
                format!("res://{d}")
            }
        }
        _ => "res://tests".to_string(),
    };
    match chosen {
        "gut" => {
            if !gut_script.exists() {
                run.error = Some("gut_no_encontrado: falta addons/gut/gut_cmdln.gd (instala GUT o usa framework=script)".into());
            } else {
                let report_rel = ".heren/reports/gut-junit.xml";
                let _ = std::fs::create_dir_all(proj.join(".heren/reports"));
                let report_arg = format!("-gjunit_xml_file=res://{report_rel}");
                let gdir_arg = format!("-gdir={dir_res}");
                let (code, out) = run_command_capture(
                    &godot,
                    &[
                        "--headless",
                        "--path",
                        project_path,
                        "-s",
                        "addons/gut/gut_cmdln.gd",
                        &gdir_arg,
                        &report_arg,
                        "-gexit",
                    ],
                );
                run.exit_code = code;
                combined.push_str(&out);
                run.report_path = Some(report_rel.to_string());
                match std::fs::read_to_string(proj.join(report_rel)) {
                    Ok(xml) => match parse_junit_counts(&xml) {
                        Some((tests, failures, errors, skipped)) => {
                            run.tests = tests;
                            run.failures = failures;
                            run.errors = errors;
                            run.skipped = skipped;
                            run.passed = tests - failures - errors - skipped;
                            if tests == 0 {
                                run.error = Some(format!(
                                    "sin_tests: GUT no ejecuto tests en {dir_res} (su exit 0 es trampa clasica)"
                                ));
                            } else {
                                run.ok = failures == 0 && errors == 0;
                            }
                        }
                        None => {
                            run.error =
                                Some("gut_report_invalido: JUnit de GUT sin testsuite".into())
                        }
                    },
                    Err(e) => {
                        run.error = Some(format!("gut_sin_reporte: {e} (revisa output_tail)"))
                    }
                }
            }
        }
        "gdunit" => {
            if !gdunit_script.exists() {
                run.error =
                    Some("gdunit_no_encontrado: falta addons/gdUnit4/bin/GdUnitCmdTool.gd".into());
            } else {
                let (code, out) = run_command_capture(
                    &godot,
                    &[
                        "--headless",
                        "--path",
                        project_path,
                        "-s",
                        "res://addons/gdUnit4/bin/GdUnitCmdTool.gd",
                        "-a",
                        &dir_res,
                        "--ignoreHeadlessMode",
                    ],
                );
                run.exit_code = code;
                combined.push_str(&out);
                match find_gdunit_results(proj) {
                    Some(report) => {
                        run.report_path = Some(report.to_string_lossy().to_string());
                        match std::fs::read_to_string(&report) {
                            Ok(xml) => match parse_junit_counts(&xml) {
                                Some((tests, failures, errors, skipped)) => {
                                    run.tests = tests;
                                    run.failures = failures;
                                    run.errors = errors;
                                    run.skipped = skipped;
                                    run.passed = tests - failures - errors - skipped;
                                    if tests == 0 {
                                        run.error = Some(format!(
                                            "sin_tests: gdUnit4 no ejecuto tests en {dir_res}"
                                        ));
                                    } else {
                                        run.ok = failures == 0 && errors == 0;
                                    }
                                }
                                None => {
                                    run.error = Some(
                                        "gdunit_report_invalido: results.xml sin testsuite".into(),
                                    )
                                }
                            },
                            Err(e) => run.error = Some(format!("gdunit_sin_reporte: {e}")),
                        }
                    }
                    None => {
                        run.error = Some(if code == Some(103) {
                            "gdunit_headless: falta --ignoreHeadlessMode (exit 103)".into()
                        } else {
                            "gdunit_sin_reporte: no se genero results.xml (sin tests? revisa output_tail)".into()
                        });
                    }
                }
            }
        }
        _ => {
            let script_res: Option<String> = match script_path {
                Some(s) if !s.is_empty() => Some(if s.starts_with("res://") {
                    s.to_string()
                } else {
                    format!("res://{s}")
                }),
                _ => ["tests/run_tests.gd", "run_tests.gd"]
                    .iter()
                    .find(|c| proj.join(c).exists())
                    .map(|c| format!("res://{c}")),
            };
            match script_res {
                None => {
                    run.error = Some("no_test_framework: instala GUT o gdUnit4, o pasa script_path / tests/run_tests.gd".into());
                }
                Some(script) => {
                    let (code, out) = run_command_capture(
                        &godot,
                        &["--headless", "--path", project_path, "--script", &script],
                    );
                    run.exit_code = code;
                    combined.push_str(&out);
                    match parse_script_result(&out) {
                        Some((passed, failed)) => {
                            run.passed = passed;
                            run.failures = failed;
                            run.tests = passed + failed;
                            run.ok = failed == 0 && passed > 0;
                            if passed == 0 && failed == 0 {
                                run.error = Some("sin_tests: el runner no reporta tests (RESULT: N passed, M failed)".into());
                            }
                        }
                        None => {
                            run.ok = code == Some(0);
                            if !run.ok {
                                run.error = Some("runner_sin_resultado: sin linea RESULT y exit!=0 (revisa output_tail)".into());
                            }
                        }
                    }
                }
            }
        }
    }
    run.output_tail = tail_text(&combined, 3000);
    run.duration_ms = started.elapsed().as_millis();
    run
}

/// Resultado de un export headless (`--export-release`).
#[derive(Serialize, Clone)]
pub struct ExportRun {
    pub ok: bool,
    pub preset: String,
    pub available_presets: Vec<String>,
    pub output_path: Option<String>,
    pub exit_code: Option<i32>,
    pub duration_ms: u128,
    pub output_tail: String,
    pub error: Option<String>,
}

/// Parsea (name, export_path) de cada [preset.N] en export_presets.cfg.
fn parse_export_presets(cfg_text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    let push_cur = |cur: &mut Option<(String, String)>, out: &mut Vec<(String, String)>| {
        if let Some((name, path)) = cur.take() {
            if !name.is_empty() {
                out.push((name, path));
            }
        }
    };
    for raw in cfg_text.lines() {
        let line = raw.trim();
        if line.starts_with("[preset.") {
            push_cur(&mut cur, &mut out);
            cur = Some((String::new(), String::new()));
        } else if let Some(slot) = cur.as_mut() {
            if let Some(v) = line.strip_prefix("name=") {
                slot.0 = v.trim().trim_matches('"').to_string();
            } else if let Some(v) = line.strip_prefix("export_path=") {
                slot.1 = v.trim().trim_matches('"').to_string();
            }
        }
    }
    push_cur(&mut cur, &mut out);
    out
}

/// Nombre de la carpeta de templates para una version: "4.8.stable", "4.7.1.stable"...
fn templates_version_name(ver: (u64, u64, u64, u8, u64)) -> String {
    let (maj, min, patch, rank, stage) = ver;
    let word = match rank {
        5 => "stable".to_string(),
        4 => format!("rc{stage}"),
        3 => format!("beta{stage}"),
        2 => format!("alpha{stage}"),
        _ => format!("dev{stage}"),
    };
    if patch > 0 {
        format!("{maj}.{min}.{patch}.{word}")
    } else {
        format!("{maj}.{min}.{word}")
    }
}

fn export_templates_dir_for(godot_exe: &Path) -> Option<PathBuf> {
    let ver_name = godot_exe
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(parse_godot_version)
        .map(templates_version_name)?;
    if let Ok(appdata) = std::env::var("APPDATA") {
        return Some(
            Path::new(&appdata)
                .join("Godot")
                .join("export_templates")
                .join(ver_name),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        return Some(
            Path::new(&home)
                .join(".local")
                .join("share")
                .join("godot")
                .join("export_templates")
                .join(ver_name),
        );
    }
    None
}

fn resolve_output_path(proj: &Path, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("res://") {
        return proj.join(rest);
    }
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        proj.join(p)
    }
}

/// Export headless de un preset (`godot --headless --export-release`).
/// Errores accionables: presets ausentes, templates no instalados (ruta
/// exacta), output no definido. La salida la escribe Godot.
#[allow(clippy::too_many_arguments)]
pub fn run_export(
    project_path: &str,
    godot_path: Option<&str>,
    preset: Option<&str>,
    output_path: Option<&str>,
) -> ExportRun {
    let started = std::time::Instant::now();
    let mut run = ExportRun {
        ok: false,
        preset: String::new(),
        available_presets: Vec::new(),
        output_path: None,
        exit_code: None,
        duration_ms: 0,
        output_tail: String::new(),
        error: None,
    };
    let godot = match godot_path {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => match find_godot_executable() {
            Some(g) => g,
            None => {
                run.error =
                    Some("no_godot: no se encontro ejecutable Godot (set GODOT_EXE)".into());
                run.duration_ms = started.elapsed().as_millis();
                return run;
            }
        },
    };
    let proj = Path::new(project_path);
    let cfg_text = match std::fs::read_to_string(proj.join("export_presets.cfg")) {
        Ok(t) => t,
        Err(e) => {
            run.error = Some(format!(
                "presets_no_encontrados: export_presets.cfg en {project_path}: {e}"
            ));
            run.duration_ms = started.elapsed().as_millis();
            return run;
        }
    };
    let presets = parse_export_presets(&cfg_text);
    run.available_presets = presets.iter().map(|(n, _)| n.clone()).collect();
    if presets.is_empty() {
        run.error = Some("sin_presets: export_presets.cfg no define ningun preset".into());
        run.duration_ms = started.elapsed().as_millis();
        return run;
    }
    let chosen = match preset {
        Some(want) => match presets.iter().find(|(n, _)| n == want) {
            Some(p) => p.clone(),
            None => {
                run.error = Some(format!(
                    "preset_desconocido: '{want}'. Disponibles: {}",
                    run.available_presets.join(", ")
                ));
                run.duration_ms = started.elapsed().as_millis();
                return run;
            }
        },
        None => presets[0].clone(),
    };
    run.preset = chosen.0.clone();
    match export_templates_dir_for(Path::new(&godot)) {
        Some(dir) => {
            let populated =
                dir.exists() && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some());
            if !populated {
                run.error = Some(format!(
                    "templates_no_instalados: falta {} (Editor > Export > Manage Export Templates)",
                    dir.display()
                ));
                run.duration_ms = started.elapsed().as_millis();
                return run;
            }
        }
        None => {
            run.error =
                Some("templates_sin_ruta: no pude resolver el dir de export templates".into());
            run.duration_ms = started.elapsed().as_millis();
            return run;
        }
    }
    let output: PathBuf = match output_path {
        Some(o) if !o.is_empty() => resolve_output_path(proj, o),
        _ if !chosen.1.is_empty() => resolve_output_path(proj, &chosen.1),
        _ => {
            run.error = Some(
                "output_path_requerido: pasa output_path (el preset no define export_path)".into(),
            );
            run.duration_ms = started.elapsed().as_millis();
            return run;
        }
    };
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    run.output_path = Some(output.to_string_lossy().to_string());
    let (code, out) = run_command_capture(
        &godot,
        &[
            "--headless",
            "--path",
            project_path,
            "--export-release",
            &chosen.0,
            &output.to_string_lossy(),
        ],
    );
    run.exit_code = code;
    run.output_tail = tail_text(&out, 3000);
    run.ok = code == Some(0) && output.exists();
    if !run.ok && run.error.is_none() {
        run.error = Some(format!(
            "export_fallido: exit={code:?} (revisa output_tail; templates del preset?)"
        ));
    }
    run.duration_ms = started.elapsed().as_millis();
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_preset_parsing_and_template_names() {
        let cfg = "\n[preset.0]\n\nname=\"Windows Desktop\"\nplatform=\"Windows Desktop\"\nexport_path=\"build/win/game.exe\"\n\n[preset.1]\n\nname=\"Linux/X11\"\nplatform=\"Linux/X11\"\nexport_path=\"\"\n";
        let parsed = parse_export_presets(cfg);
        assert_eq!(parsed.len(), 2, "presets parseados: {parsed:?}");
        assert_eq!(parsed[0].0, "Windows Desktop");
        assert_eq!(parsed[0].1, "build/win/game.exe");
        assert_eq!(parsed[1].0, "Linux/X11");
        assert_eq!(parsed[1].1, "");
        assert_eq!(templates_version_name((4, 8, 0, 5, 0)), "4.8.stable");
        assert_eq!(templates_version_name((4, 7, 1, 5, 0)), "4.7.1.stable");
        assert_eq!(templates_version_name((4, 8, 0, 3, 3)), "4.8.beta3");
    }

    #[test]
    fn test_result_parsers() {
        // GUT junit (raiz testsuites) y gdUnit results.xml comparten parseo.
        let gut = r#"<testsuites tests="5" failures="1" errors="0" skipped="1"></testsuites>"#;
        assert_eq!(parse_junit_counts(gut), Some((5, 1, 0, 1)));
        let gd = r#"<testsuites name="gdUnit" tests="3" failures="0" errors="1"></testsuites>"#;
        assert_eq!(parse_junit_counts(gd), Some((3, 0, 1, 0)));
        assert!(parse_junit_counts("<html>sin tests</html>").is_none());
        // Runner script: convencion RESULT con trampa de numero extra al final.
        assert_eq!(
            parse_script_result("RESULT: 2 passed, 0 failed"),
            Some((2, 0))
        );
        assert_eq!(
            parse_script_result("1 passed, 1 failed (3 total)"),
            Some((1, 1))
        );
        assert!(parse_script_result("sin resumen aqui").is_none());
    }

    #[test]
    fn godot_version_parse_and_order() {
        let cases: &[((u64, u64, u64, u8, u64), &str)] = &[
            ((4, 8, 0, 5, 0), "Godot_v4.8-stable_win64.exe"),
            ((4, 7, 1, 5, 0), "Godot_v4.7.1-stable_win64.exe"),
            ((4, 8, 0, 3, 3), "Godot_v4.8-beta3_win64.exe"),
            ((4, 7, 0, 4, 2), "Godot_v4.7-rc2_win64.exe"),
            ((4, 6, 1, 5, 0), "Godot_v4.6.1-stable_win64_console.exe"),
        ];
        for (want, name) in cases {
            assert_eq!(parse_godot_version(name), Some(*want), "{name}");
        }
        assert!(
            parse_godot_version("Godot_v4.8-stable_win64.exe")
                > parse_godot_version("Godot_v4.7.1-stable_win64.exe")
        );
        assert!(
            parse_godot_version("Godot_v4.8-beta3_win64.exe")
                > parse_godot_version("Godot_v4.7.1-stable_win64.exe"),
            "minor manda sobre estabilidad"
        );
        assert!(parse_godot_version("godot.windows.editor.x86_64.exe").is_none());
    }

    #[test]
    fn normalize_cmd_path_slashes_trailing() {
        assert_eq!(normalize_cmd_path(r"D:\proj\"), "d:/proj");
        assert_eq!(normalize_cmd_path("D:/proj"), "d:/proj");
        assert_eq!(
            normalize_cmd_path(r"D:\proj"),
            normalize_cmd_path("D:/proj/")
        );
    }

    /// El CSV real de wmic es `Node,CommandLine,ProcessId`. El parser debe
    /// tomar la CommandLine (parts[1]) y el PID (parts[2]) — no al revés.
    /// Bug 2026-08-04: índices invertidos → godot_processes_for() siempre
    /// vacío → session/open lanzaba un editor duplicado con el original abierto.
    #[test]
    fn wmic_csv_parse_extracts_pid() {
        let stdout = r#"Node,CommandLine,ProcessId
DESKTOP-C36BCKD,"D:\Mis Juegos\Godot\Godot_v4.7.1-stable_win64.exe" --editor --path "D:/Mis Juegos/project_rat",15884"#;
        let procs = parse_wmic_output(stdout, "d:/mis juegos/project_rat");
        assert_eq!(procs.len(), 1, "debe detectar 1 proceso: {procs:?}");
        assert_eq!(procs[0].0, 15884);
        assert!(
            procs[0].1.contains("--editor"),
            "CommandLine debe contener --editor"
        );
    }

    /// Un editor ya abierto para el proyecto debe detectarse (no duplicar).
    #[test]
    fn wmic_csv_editor_detected_for_project() {
        let stdout = r#"Node,CommandLine,ProcessId
DESKTOP-C36BCKD,"D:\Mis Juegos\Godot\Godot_v4.7.1-stable_win64.exe" --editor --path "D:/Mis Juegos/project_rat",15884"#;
        let proj_norm = normalize_cmd_path(r"D:\Mis Juegos\project_rat");
        let procs = parse_wmic_output(stdout, &proj_norm);
        assert_eq!(procs.len(), 1, "cmd debe contener {proj_norm}: {procs:?}");
    }

    /// Editor abierto con DOBLE CLIC en project.godot — CommandLine SIN
    /// `--editor` ni `--path`. Bug 2026-08-08: se descartaba → session/open no
    /// detectaba el editor que el usuario abrió manualmente → lanzaba duplicado
    /// o "no editor connected". Ahora `project.godot` en la cmdline basta, y
    /// los backslashes de Windows se normalizan a `/` (la CommandLine real usa
    /// `D:\proj\project.godot`, y proj_norm es `d:/proj`).
    #[test]
    fn wmic_csv_editor_detected_via_project_dot_godot() {
        let stdout = r#"Node,CommandLine,ProcessId
DESKTOP-C36BCKD,"D:\Mis Juegos\Godot\Godot_v4.7.1-stable_win64.exe" "D:\Mis Juegos\project_rat\project.godot",16200"#;
        let proj_norm = normalize_cmd_path(r"D:\Mis Juegos\project_rat");
        let procs = parse_wmic_output(stdout, &proj_norm);
        assert_eq!(procs.len(), 1, "doble clic debe detectarse: {procs:?}");
        assert_eq!(procs[0].0, 16200);
        assert!(
            !procs[0].1.contains("--editor") && !procs[0].1.contains("--path"),
            "caso real: doble clic NO lleva --editor ni --path"
        );
    }

    /// CIM (PowerShell) CSV: header `"ProcessId","CommandLine"` + línea con
    /// comillas y backslashes. El parser debe extraer PID y CommandLine.
    #[test]
    fn cim_csv_parse_extracts_pid_and_cmd() {
        let stdout = "\"ProcessId\",\"CommandLine\"\n\"15884\",\"D:\\Mis Juegos\\Godot\\Godot_v4.7.1-stable_win64.exe\" --editor --path \"D:/Mis Juegos/project_rat\"\n";
        let procs = parse_cim_output(stdout, "d:/mis juegos/project_rat");
        assert_eq!(procs.len(), 1, "debe detectar 1 proceso: {procs:?}");
        assert_eq!(procs[0].0, 15884);
        assert!(procs[0].1.contains("--editor"));
    }

    /// CIM CSV con COMAS dentro de la CommandLine (path con comas) — el parser
    /// debe respetar las comillas (wmic `splitn(3, ',')` se rompía aquí).
    #[test]
    fn cim_csv_handles_commas_in_cmdline() {
        let stdout = "\"ProcessId\",\"CommandLine\"\n\"16200\",\"D:\\Mis Juegos\\Godot\\Godot_v4.7.1-stable_win64.exe\" \"D:\\Mis Juegos\\proj, con coma\\project.godot\"\n";
        let procs = parse_cim_output(stdout, "d:/mis juegos/proj, con coma");
        assert_eq!(procs.len(), 1, "debe parsear cmdline con comas: {procs:?}");
        assert_eq!(procs[0].0, 16200);
    }

    /// CIM CSV con comillas escapadas ("" = comilla literal en el path).
    #[test]
    fn parse_csv_line_handles_escaped_quotes() {
        let fields = parse_csv_line("\"a\"\"b\",\"c,d\",e");
        assert_eq!(fields, vec!["a\"b", "c,d", "e"]);
    }

    /// Output REAL de PowerShell ConvertTo-Csv: las comillas internas del
    /// CommandLine se escapan como `""` (verificado 2026-08-15 contra editor
    /// vivo). El parser debe reconstruir el cmdline con comillas simples.
    #[test]
    fn cim_csv_real_powershell_escaped_quotes() {
        let stdout = "\"ProcessId\",\"CommandLine\"\n\"12284\",\"\"\"D:\\Mis Juegos\\Godot\\Godot_v4.7.1-stable_win64.exe\"\" --editor --path \"\"D:/Mis Juegos/GodotMCP/heren-mcp/.temp/e2e_complex\"\"\"\n";
        let procs = parse_cim_output(stdout, "d:/mis juegos/godotmcp/heren-mcp/.temp/e2e_complex");
        assert_eq!(procs.len(), 1, "output real de PowerShell: {procs:?}");
        assert_eq!(procs[0].0, 12284);
        // El cmdline reconstruido es crudo (con mayúsculas); el filtro hace
        // lowercase internamente (is_editor_cmdline_for). Verificar aquí con
        // lowercase para reflejar el comportamiento real.
        let cmd = procs[0].1.to_lowercase();
        assert!(cmd.contains("--editor"), "cmdline: {cmd}");
        assert!(
            cmd.contains("d:/mis juegos/godotmcp/heren-mcp/.temp/e2e_complex"),
            "cmdline: {cmd}"
        );
    }

    /// decode_win_output: UTF-16LE con BOM (PowerShell a veces lo emite).
    #[test]
    fn decode_win_output_utf16le() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "ProcessId,CommandLine".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let s = decode_win_output(&bytes);
        assert_eq!(s, "ProcessId,CommandLine");
    }

    /// decode_win_output: UTF-8 normal sin BOM.
    #[test]
    fn decode_win_output_utf8() {
        assert_eq!(decode_win_output(b"hello"), "hello");
    }

    /// tasklist CSV: header + línea Godot → PID extraído, cmdline vacío.
    #[test]
    fn tasklist_csv_parse_extracts_godot_pids() {
        let stdout = "\"Image Name\",\"PID\",\"Session Name\",\"Session#\",\"Mem Usage\",\"Status\",\"User Name\",\"CPU Time\",\"Window Title\"\n\"Godot_v4.7.1-stable_win64.exe\",\"15884\",\"Console\",\"1\",\"123,456 K\",\"Running\",\"USER\",\"0:00:05\",\"Project Rat - Godot Engine\"\n";
        let procs = parse_tasklist_output(stdout);
        assert_eq!(procs.len(), 1, "debe detectar 1 Godot: {procs:?}");
        assert_eq!(procs[0].0, 15884);
        assert!(procs[0].1.is_empty(), "tasklist no da CommandLine");
    }

    /// tasklist CSV: procesos NO-Godot se ignoran (Mem Usage con comas no rompe).
    #[test]
    fn tasklist_csv_ignores_non_godot() {
        let stdout = "\"Image Name\",\"PID\",\"Session Name\",\"Session#\",\"Mem Usage\",\"Status\",\"User Name\",\"CPU Time\",\"Window Title\"\n\"explorer.exe\",\"1234\",\"Console\",\"1\",\"45,678 K\",\"Running\",\"USER\",\"0:00:01\",\"\"\n\"Godot_v4.7.1-stable_win64.exe\",\"15884\",\"Console\",\"1\",\"123,456 K\",\"Running\",\"USER\",\"0:00:05\",\"Project Rat - Godot Engine\"\n";
        let procs = parse_tasklist_output(stdout);
        assert_eq!(procs.len(), 1, "solo Godot: {procs:?}");
        assert_eq!(procs[0].0, 15884);
    }

    /// BUG RAÍZ del sync roto (2026-08-08): `collect_files` recursivo perdía
    /// el prefijo de subdirectorio → `handlers/a.gd` salía como `a.gd` → el
    /// sync copiaba contra rutas inexistentes y fallaba SILENCIOSO → los
    /// handlers nunca se actualizaban → core nuevo + handlers viejos.
    #[test]
    fn collect_files_preserves_subdir_prefix() {
        let dir = std::env::temp_dir().join("heren_collect");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("handlers")).unwrap();
        std::fs::write(dir.join("plugin.cfg"), "x").unwrap();
        std::fs::write(dir.join("handlers").join("a.gd"), "x").unwrap();
        std::fs::write(dir.join("handlers").join("b.gd"), "x").unwrap();
        let files = collect_files(&dir);
        assert!(
            files.contains(&PathBuf::from("plugin.cfg")),
            "raiz: {files:?}"
        );
        assert!(
            files.contains(&PathBuf::from("handlers").join("a.gd")),
            "handler con prefijo handlers/: {files:?}"
        );
        assert!(
            files.contains(&PathBuf::from("handlers").join("b.gd")),
            "handler con prefijo handlers/: {files:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Auto-reload §0.13 (fix 2026-09-10): `ensure_plugin_installed` debe
    /// ser idempotente y barato en la segunda llamada (no panic, no escritura).
    /// La invariante completa (changed=true tras modificación de source) está
    /// cubierta por `ensure_editor_connected` en integración; aquí validamos
    /// el camino feliz que el auto-reload depende.
    #[test]
    fn ensure_plugin_installed_is_idempotent() {
        // Crear proyecto mínimo sin tocar el workspace real (ensure_plugin_installed
        // usa plugin_source() hardcoded al workspace, pero tolera que el destino
        // no exista: crea los directorios y copia).
        let project = std::env::temp_dir().join("heren_idem_proj");
        let _ = std::fs::remove_dir_all(&project);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("project.godot"),
            "[application]\nconfig/name=\"test\"\n",
        )
        .unwrap();
        // 1ª llamada: source nuevo en destino → debe copiar (changed=true).
        let (changed1, msg1) = ensure_plugin_installed(project.to_str().unwrap());
        assert!(
            changed1,
            "1ª llamada contra destino vacío debe devolver changed=true (sync inicial): {msg1}"
        );
        // 2ª llamada: source y destino idénticos → debe ser NO-OP.
        let (changed2, msg2) = ensure_plugin_installed(project.to_str().unwrap());
        assert!(
            !changed2,
            "2ª llamada con destino ya sincronizado debe devolver changed=false (idempotente): {msg2}"
        );
        let _ = std::fs::remove_dir_all(&project);
    }

    /// 🐛 BUG CRÍTICO (2026-09-27, reportado por General Beria): el sync
    /// borraba los `.uid` sidecars que Godot 4.4+ genera junto a cada script,
    /// y eso devolvía `changed=true` en CADA tool call. `ensure_editor_connected`
    /// interpretando eso como "plugin stale" → `close_editor()` + relaunch
    /// perpetuo. El usuario veía cómo Godot se cerraba y abría en cada llamada.
    ///
    /// Por qué el test de idempotencia de arriba NO lo detectaba: usa un
    /// destino VACÍO (recién creado), sin los `.uid` que Godot genera al
    /// importar un proyecto real. El camino feliz estaba cubierto; el mundo
    /// real no.
    #[test]
    fn ensure_plugin_installed_ignores_godot_uid_sidecars() {
        let project = std::env::temp_dir().join("heren_uid_proj");
        let _ = std::fs::remove_dir_all(&project);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            project.join("project.godot"),
            "[application]\nconfig/name=\"test\"\n",
        )
        .unwrap();

        // 1ª llamada: instala el plugin (changed=true).
        let (changed1, msg1) = ensure_plugin_installed(project.to_str().unwrap());
        assert!(changed1, "sync inicial debe copiar: {msg1}");

        // Simular Godot 4.4+ importando el proyecto: crear un `.uid` por cada
        // script, tanto en el top-level como en subdirectorios (handlers/, tests/).
        let dst = project.join("addons").join("heren");
        let mut uids = 0usize;
        for rel in collect_files(&dst) {
            if rel.extension().is_some_and(|e| e == "gd") {
                let mut uid = dst.join(&rel);
                uid.set_extension("gd.uid");
                std::fs::write(&uid, b"uid://herenfixture\n").unwrap();
                uids += 1;
            }
        }
        assert!(uids > 0, "el plugin debe tener scripts .gd para crear .uid");

        // 2ª llamada: los `.uid` NO son un cambio → NO-OP.
        let (changed2, msg2) = ensure_plugin_installed(project.to_str().unwrap());
        assert!(
            !changed2,
            "los .uid de Godot NO deben contar como cambio — provocaban \
             kill+relaunch del editor en cada tool call: {msg2}"
        );

        // Y los `.uid` deben SEGUIR ahí: son de Godot, no nuestros.
        // (Se cuenta en disco, no vía collect_files: esa ya los filtra.)
        fn count_uids(dir: &std::path::Path) -> usize {
            let mut n = 0;
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        n += count_uids(&p);
                    } else if p.extension().is_some_and(|x| x == "uid") {
                        n += 1;
                    }
                }
            }
            n
        }
        let survived = count_uids(&dst);
        assert_eq!(
            survived, uids,
            "los .uid deben sobrevivir al sync ({survived} de {uids})"
        );

        let _ = std::fs::remove_dir_all(&project);
    }

    const CANONICAL: &str = "enabled=PackedStringArray(\"res://addons/heren/plugin.cfg\")";

    fn write_project(dir: &std::path::Path, content: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("project.godot"), content).unwrap();
    }

    fn read_enabled_lines(dir: &std::path::Path) -> Vec<String> {
        let text = std::fs::read_to_string(dir.join("project.godot")).unwrap();
        text.lines()
            .filter(|l| l.trim().starts_with("enabled="))
            .map(|l| l.trim().to_string())
            .collect()
    }

    /// Bug: `enabled=PackedStringArray()` (editor vivo guardó al salir sin plugin).
    /// Debe normalizarse a la línea canónica — 1 sola línea, sin duplicar.
    #[test]
    fn enable_normalizes_empty_array() {
        let dir = std::env::temp_dir().join("heren_enable_empty");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(
            &dir,
            "[application]\nconfig/name=\"test\"\n\n[editor_plugins]\nenabled=PackedStringArray()\n",
        );
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(matches!(result, Ok(true)), "debe escribir: {result:?}");
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1, "exactamente 1 línea enabled: {lines:?}");
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fix manual previo dejó `enabled=PackedStringArray("heren")` (nombre desnudo).
    /// Debe normalizarse a la ruta completa — sin duplicar.
    #[test]
    fn enable_normalizes_bare_name() {
        let dir = std::env::temp_dir().join("heren_enable_bare");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(
            &dir,
            "[application]\nconfig/name=\"test\"\n\n[editor_plugins]\nenabled=PackedStringArray(\"heren\")\n",
        );
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(matches!(result, Ok(true)), "debe escribir: {result:?}");
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1, "exactamente 1 línea enabled: {lines:?}");
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Duplicadas (ruta + nombre) — la normalización debe colapsarlas a 1.
    #[test]
    fn enable_collapses_duplicates() {
        let dir = std::env::temp_dir().join("heren_enable_dup");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(
            &dir,
            "[application]\nconfig/name=\"test\"\n\n[editor_plugins]\nenabled=PackedStringArray(\"res://addons/heren/plugin.cfg\")\nenabled=PackedStringArray(\"heren\")\n",
        );
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(matches!(result, Ok(true)), "debe escribir: {result:?}");
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1, "exactamente 1 línea enabled: {lines:?}");
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Sin sección [editor_plugins] — debe crearla con la línea canónica.
    #[test]
    fn enable_creates_section_when_missing() {
        let dir = std::env::temp_dir().join("heren_enable_nosect");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(&dir, "[application]\nconfig/name=\"test\"\n");
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(matches!(result, Ok(true)), "debe escribir: {result:?}");
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1, "exactamente 1 línea enabled: {lines:?}");
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Idempotencia: ya canónico → NO debe escribir, pero devolver Ok(false)
    /// (éxito), NUNCA Err. Bug 2026-08-08: el `false` idempotente se trataba
    /// como fallo y session/open no lanzaba el editor.
    #[test]
    fn enable_is_idempotent_when_canonical() {
        let dir = std::env::temp_dir().join("heren_enable_idem");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(
            &dir,
            &format!("[application]\nconfig/name=\"test\"\n\n[editor_plugins]\n{CANONICAL}\n"),
        );
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(
            matches!(result, Ok(false)),
            "ya canónico = Ok(false), NO Err: {result:?}"
        );
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// La sección [editor_plugins] vacía (sin línea enabled) → añadir dentro,
    /// NO crear una segunda sección duplicada al final.
    #[test]
    fn enable_adds_line_inside_existing_empty_section() {
        let dir = std::env::temp_dir().join("heren_enable_empty_section");
        let _ = std::fs::remove_dir_all(&dir);
        write_project(
            &dir,
            "[application]\nconfig/name=\"test\"\n\n[editor_plugins]\n\n[application]\nconfig/version=\"1\"\n",
        );
        let result = enable_plugin_in_project(dir.to_str().unwrap());
        assert!(matches!(result, Ok(true)), "debe escribir: {result:?}");
        let text = std::fs::read_to_string(dir.join("project.godot")).unwrap();
        assert_eq!(
            text.matches("[editor_plugins]").count(),
            1,
            "solo 1 sección editor_plugins, no duplicada"
        );
        let lines = read_enabled_lines(&dir);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], CANONICAL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Launcher NO debe abortar cuando el plugin YA está habilitado (Ok(false)).
    /// Bug 2026-08-08: `launch_editor` trataba el false idempotente como fallo
    /// → session/open decía "enable_plugin_in_project failed" con el plugin
    /// perfectamente habilitado → auto-launch roto en proyectos ya canónicos.
    #[test]
    fn enable_error_is_real_failure_not_idempotent() {
        let dir = std::env::temp_dir().join("heren_enable_missing");
        let _ = std::fs::remove_dir_all(&dir);
        // Proyecto inexistente → Err real (no Ok(false)).
        let result = enable_plugin_in_project(&dir.join("nope").to_string_lossy());
        assert!(
            result.is_err(),
            "proyecto inexistente = Err real: {result:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Debugger unificado: `plugin_integrity` debe detectar archivos stale
    /// (mezcla tóxica core-nuevo + handlers-viejos que crashea el editor).
    /// Usa el SOURCE real (plugin_source default) como referencia y un
    /// proyecto fake con los mismos archivos: plugin.cfg ok + handler stale.
    #[test]
    fn integrity_detects_stale_and_orphan() {
        let src = plugin_source();
        if !src.join("plugin.cfg").exists() {
            eprintln!("skip: plugin source no disponible");
            return;
        }
        let proj = std::env::temp_dir().join("heren_int_proj");
        let _ = std::fs::remove_dir_all(&proj);
        std::fs::create_dir_all(proj.join("addons").join("heren").join("handlers")).unwrap();
        // Copiar TODO el source al proyecto fake (idéntico → todo "ok").
        let mut copy_errs: Vec<String> = Vec::new();
        for rel in collect_files(&src) {
            let from = src.join(&rel);
            let to = proj.join("addons").join("heren").join(&rel);
            if let Some(p) = to.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Err(e) = std::fs::copy(&from, &to) {
                copy_errs.push(format!("{}: {e}", rel.display()));
            }
        }
        assert!(
            copy_errs.is_empty(),
            "copiar source al fake no debe fallar: {copy_errs:?}"
        );
        // Corromper 1 handler (como project_rat: core nuevo + handler viejo).
        std::fs::write(
            proj.join("addons")
                .join("heren")
                .join("handlers")
                .join("debug_handlers.gd"),
            "func old_api() -> void:\n\tpass\n",
        )
        .unwrap();
        // Orphan: archivo NUESTRO que no existe en source (p. ej. un handler
        // que se archivó pero quedó en el proyecto del usuario).
        // ⚠️ NO usamos un `.uid` como ejemplo: esos son de Godot y el sync los
        // respeta a propósito (ver `is_godot_generated`).
        std::fs::write(
            proj.join("addons")
                .join("heren")
                .join("handlers")
                .join("ghost.gd"),
            "extends Node\n",
        )
        .unwrap();

        let report = plugin_integrity(proj.to_str().unwrap());
        let plugin_cfg = report.iter().find(|f| f.rel == "plugin.cfg");
        assert!(
            matches!(plugin_cfg.map(|f| f.status.as_str()), Some("ok")),
            "plugin.cfg debe estar ok: {report:?}"
        );
        let dbg = report
            .iter()
            .find(|f| f.rel == "handlers/debug_handlers.gd");
        assert!(
            matches!(dbg.map(|f| f.status.as_str()), Some("stale")),
            "debug_handlers.gd debe estar stale (mezcla toxica): {report:?}"
        );
        let ghost = report.iter().find(|f| f.rel == "handlers/ghost.gd");
        assert!(
            matches!(ghost.map(|f| f.status.as_str()), Some("orphan")),
            "ghost.gd debe ser orphan: {report:?}"
        );
        // Los `.uid` de Godot no son asunto nuestro: no aparecen en el reporte
        // (si aparecieran, cada proyecto real tendría N "orphans" falsos).
        assert!(
            !report.iter().any(|f| f.rel.ends_with(".uid")),
            "los .uid de Godot no deben aparecer en el reporte de integridad: {report:?}"
        );
        let _ = std::fs::remove_dir_all(&proj);
    }
}
