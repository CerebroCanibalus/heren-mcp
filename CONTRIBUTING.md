# Contribuir a Heren MCP

Gracias por tu interés en mejorar Heren MCP. Este documento es la guía viva del
proyecto: qué queremos que aportes, cómo lo haces y qué esperamos en un PR.

> **Estado actual (v6.0, worker-first):** server en **Rust** (FlojoMCP) + plugin en
> **GDScript** (Godot 4.8+). Solo **6 tools** (`health`, `inspect`, `run_script`,
> `validate`, `filesystem`, `scene`); la capacidad se extiende con workers
> GDScript, no con tools nuevas. El bridge Python v3 está archivado en
> `archive/v3` — no añadas código Python.

---

## 1. Qué queremos que aportes (en orden de valor)

Como mantenedor, esto es lo que más nos ayuda, de mayor a menor impacto:

1. **Reportes de bug con repro mínimo.** Un proyecto Godot mínimo + pasos exactos +
   logs (`HEREN_LOG_FILE`) + versiones (OS, Rust, Godot, Heren). Vale más que un
   PR con código que no reproducimos.
2. **Templates nuevos.** El sistema de templates es transversal (cualquier tool
   puede instanciarlos). Añadir un `.tscn` + entrada en `metadata.json` + test
   es la contribución más útil por línea de código.
3. **Ejemplos de workers reutilizables.** Snippets que resuelven tareas reales
   (animar un personaje, armar un HUD, importar assets). Van en `docs/` o como
   recetas en el README.
4. **Documentación y traducción.** El README principal es inglés + `README.es.md`;
   `docs/API.es.md`, `docs/INSTALL.es.md` y `docs/ARCHITECTURE.md` están
   desactualizados (v4). Actualizarlos es trabajo muy valioso.
5. **Tests.** Helpers puros en `addons/heren/tests/run_tests.gd` (GDScript) y
   paridad/latencia en `crates/heren-server/tests/` (Rust).
6. **Casos edge y capturas.** Si algo se rompe en tu proyecto real, un `.tscn`
   mínimo que lo reproduzca es oro.
7. **Rendimiento medido.** Con números antes/después y `cargo bench`.

## 2. Qué NO queremos sin discusión previa

- **Tools nuevas.** El modelo worker-first (6 tools) es una decisión de diseño.
  Si crees que falta una primitiva, abre un issue primero.
- **Refactors amplios** o renombres masivos sin justificación.
- **Cambios de arquitectura** (nuevos autoloads, nuevos registries, sesiones).
- **Bumps de dependencias** sin motivo de seguridad o bug.
- **Cambios de API pública** (nombres de tools, acciones, campos del receipt) sin
  issue y sin actualizar `docs/API.md` + `docs/API.es.md`.

## 3. Cómo contribuir sin programar

- Abre un issue con un **repro mínimo** (proyecto Godot + pasos).
- Mejora la documentación o traduce (`README.es.md`, `docs/*.es.md`).
- Prueba una release pre-release y reporta lo que falle.
- Responde preguntas en Issues/Discussions.

## 4. Setup de desarrollo

### Requisitos

- Windows 10/11 (Linux/macOS parcialmente soportados, ver README).
- Rust stable (MSRV **1.88**).
- Godot **4.8** (console exe en PATH o `GODOT_EXE`).
- Git.

### Clonar y compilar

```bash
git clone https://github.com/CerebroCanibalus/heren-mcp.git
cd heren-mcp
scripts/heren-build.bat        # VsDevCmd + debug + test + release + clippy
# o directamente:
cargo build --release
```

> El `.cargo/config.toml` es **local por máquina** (linker MSVC) y está
> gitignored — no lo versiones.

### Validar el plugin GDScript

Requiere el plugin instalado en el fixture:

```bash
# 1. Sincronizar plugin al fixture (content-aware)
python scripts/install_plugin.py --project fixtures/empty_project --force

# 2. Grafo headless: detecta parse errors que rompen TODO el plugin
godot --headless --editor --path fixtures/empty_project --quit-after 6

# 3. Tests GDScript unitarios (helpers puros)
godot --headless --path fixtures/empty_project --script res://addons/heren/tests/run_tests.gd

# 4. (opcional) validador 1-click
scripts/validate_plugin.bat
```

> **Regla de oro:** un parse error en un handler rompe **todo** el plugin (el
> editor no conecta sin error visible). SIEMPRE valida el grafo headless tras
> editar handlers GDScript. El CI lo hace automáticamente.

### Tests Rust

```bash
cargo test --all                  # unit + integration
cargo clippy --all -- -D warnings # lints (pedantic activo)
cargo fmt --all -- --check        # formato
```

## 5. Flujo de contribución

1. **Fork** y rama: `git checkout -b feat/mi-contribucion` (o `fix/`, `docs/`, `test/`).
2. **Cambios pequeños y enfocados.** Un PR = un cambio coherente.
3. **Tests verdes** (Rust + GDScript + grafo headless).
4. **Commits** con Conventional Commits (ver §8).
5. **Actualiza documentación** si tocas API, tools o comportamiento.
6. **PR** con descripción clara y checklist (§10).

## 6. Cómo añadir un template (alta prioridad)

El sistema de templates es **transversal**: cualquier tool puede instanciarlos.
Modelo híbrido: templates `.tscn` + params por **nombre de nodo canónico**. NUNCA
generar el árbol con código GDScript.

### Los 3 archivos que tocar

```
addons/heren/templates/<categoria>/mi_template.tscn   # 1. el .tscn con nodos canónicos
addons/heren/templates/metadata.json                  # 2. entrada en el índice
addons/heren/tests/run_tests.gd                       # 3. test de instanciación
```

### Paso 1 — El `.tscn` con nodos canónicos

Template normal (Control 2D o Node3D). Los nodos que el agente personalizará tienen
nombres canónicos (`Fill`, `Background`, `Label`, `Icon`, `Count`). Las propiedades
setteables son directas del nodo (ColorRect `color`, Label `text`, TextureRect
`texture`). Los StyleBoxFlat van fijos en sub_resources.

### Paso 2 — Entrada en `metadata.json`

```json
{
  "name": "mi_template",
  "category": "hud",
  "description": "Qué hace y qué nodos canónicos expone",
  "file": "hud/mi_template.tscn",
  "params": [
    {"name": "color", "target": "Fill", "property": "color", "description": "Color del relleno"},
    {"name": "text", "target": ".", "property": "text", "description": "Target '.' = root"},
    {"name": "icon", "target": "Icon", "property": "texture", "resource": true, "description": "resource:true carga el path res://"}
  ]
}
```

Reglas de `params`:
- `target` → nodo hijo por path (`.` = root). `targets` (array) → mismo valor a varios nodos.
- `property` → propiedad directa del nodo. Las theme overrides funcionan
  (`theme_override_colors/font_color`).
- `resource: true` → el valor es un path `res://...` que se carga con `load()`.
- Los valores viajan por el **sistema de coordenadas**: `{x,y}` → Vector2, `{r,g,b,a}` → Color.

### Paso 3 — Test de instanciación en `run_tests.gd`

```gdscript
func _test_mi_template_instantiate() -> bool:
	var instance: Node = TemplateRegistryScript.instantiate("mi_template", {
		"color": {"r": 0.9, "g": 0.2, "b": 0.2, "a": 1.0},
	})
	if instance == null:
		push_error("instantiate(mi_template) = null")
		return false
	var fill: ColorRect = instance.get_node_or_null("Fill") as ColorRect
	if fill == null or not fill.color.is_equal_approx(Color(0.9, 0.2, 0.2, 1.0)):
		push_error("Fill no seteado")
		instance.free()
		return false
	instance.free()
	return true
```

Y registrarlo en `_init()` con
`_run("mi_template instantiate", _test_mi_template_instantiate)`.

> Los `.tscn` de templates se cargan sin importar (PackedScene directa). Un `.tscn`
> con Parse Error rompe el grafo — valida siempre.

## 7. Cómo añadir un ejemplo de worker

Los workers son el corazón del proyecto. Si tienes un patrón que resuelve algo útil
(animar un personaje, armar un HUD, importar assets), compártelo:

1. Ponlo en `docs/` o como snippet en el README con el código GDScript completo.
2. Asegúrate de que use `ctx.ensure_unique_child_name()` antes de `add_child`,
   `ctx.own()`, `ctx.mark_modified()`, y APIs dudosas con `has_method()`.
3. Si usa captura anclada, menciona el `screen_rect` y el `diff_vs_before_pct`.
4. Idealmente, añade un test en `run_tests.gd` si hay un helper puro implicado.

## 8. Cómo añadir una tool (solo si se acuerda antes)

Las tools son **primitivas**. Solo se añade una si falta una capacidad que no se
puede expresar con los workers actuales. Requiere issue previo y consenso.

Si se aprueba, sigue 4 capas:

### Paso 1 — Schema en Rust (`crates/heren-server/src/server.rs`)

```rust
#[tool(description = "MiTool (v6): op1|op2 - descripción. TODOS los args opcionales (defaults por action).")]
async fn mi_tool(
    action: String,
    project_path: Option<String>,
    // ... más args Option<>
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref())?;
    // ...
}
```

Todos los args excepto `action` son `Option<>` (el plugin aplica defaults).

### Paso 2 — Handler en GDScript (`addons/heren/handlers/`)

```gdscript
extends "res://addons/heren/handlers/heren_handler.gd"

func handle_mi_tool(args: Dictionary) -> Dictionary:
    var action: String = args.get("action", "")
    match action:
        "op1":
            return _op1(args)
        "op2":
            return _op2(args)
        _:
            return _err("action desconocida: " + action)
```

Los errores SIEMPRE devuelven `_err("mensaje")` → shape `{"ok": false, "error": ...}`.
Los éxitos devuelven `{"ok": true, ...}`.

### Paso 3 — Registrar en `editor_plugin.gd` y `dispatcher.gd`

```gdscript
# editor_plugin.gd
const MiToolHandlersScript := preload("handlers/mi_tool_handlers.gd")
var _mi_tool_handlers: Node
# en _enter_tree:
_mi_tool_handlers = MiToolHandlersScript.new()
_mi_tool_handlers.set_editor_plugin(self)
add_child(_mi_tool_handlers)
_dispatcher.register_handler("mi_tool", _mi_tool_handlers)
# en _exit_tree: queue_free + null
```

### Paso 4 — Tests

- Rust: añade la tool a `EXPECTED_TOOLS` en `tests/tools_parity.rs` (el test
  `all_tools_have_non_empty_descriptions` lo exige).
- GDScript: añade helpers puros a `addons/heren/tests/run_tests.gd` si aplica.
- Actualiza `docs/API.md`, `docs/API.es.md`, `README.md` y `AGENTS.md`.

## 9. Estilo / Code Style

### Rust

- `cargo clippy --all -- -D warnings` (pedantic activo).
- `cargo fmt --all` antes de commitear.
- Errores con `thiserror`/`ToolError`, nunca `unwrap()` en producción.
- `unsafe` solo con comentario `SAFETY`.

### GDScript

- Tabs (default de Godot), nombres `snake_case`, `_` para métodos privados.
- Toda clase handler extiende `heren_handler.gd` y usa `_err()` para errores.
- Tipado estático siempre (ver `AGENTS.md` §1).
- Comentarios en español para lógica compleja.

### Commits

Conventional Commits:

```
feat(tool): añadir mi_tool con ops op1/op2
fix(plugin): corregir parse error en node_handlers
test(core): añadir benchmarks para list_tools
refactor(cleanup): fase X - descripción
docs: actualizar CONTRIBUTING con guía de tools
```

## 10. Checklist del PR

- [ ] `cargo test --all`, `cargo clippy -D warnings`, `cargo fmt --check` verdes
- [ ] Grafo headless Godot sin `SCRIPT ERROR|Parse Error`
- [ ] `godot --headless --path fixtures/empty_project --script res://addons/heren/tests/run_tests.gd` → `N passed, 0 failed`
- [ ] Tests añadidos (Rust o GDScript) cuando aplica
- [ ] Documentación actualizada (`README.md`, `README.es.md`, `docs/API*.md`, `AGENTS.md`)
- [ ] Sin breaking changes sin justificación
- [ ] Descripción clara del PR: qué, por qué y cómo probarlo

## 11. Reportar bugs / Reporting Bugs

Busca en [Issues](https://github.com/CerebroCanibalus/heren-mcp/issues) antes.

```markdown
**Descripción:** breve descripción

**Pasos para reproducir:** 1. ... 2. ...

**Esperado:** ... **Actual:** ...

**Entorno:**
- OS: Windows 11 / Ubuntu 22.04
- Rust: stable (rustc --version)
- Godot: 4.8-stable
- Versión Heren MCP: 6.0.0

**Logs:** (usar HEREN_LOG_FILE=...) y **Configuración MCP:**
```

## 12. Estructura del proyecto / Project Structure

```
heren-mcp/
├── crates/heren-server/        # server Rust (src/: editor, launcher, pure, registry, server, ws_plugin_server)
│   ├── src/pure.rs             # helpers puros + tests
│   ├── src/constants.rs        # constantes (puerto, timeouts)
│   └── tests/                  # tools_parity, tool_latency, registry_mutability, ws_plugin
├── addons/heren/               # plugin Godot (FUENTE DE VERDAD)
│   ├── handlers/               # heren_handler.gd (base) + handlers por dominio
│   ├── templates/              # .tscn prefabricados + metadata.json (sistema transversal)
│   ├── template_registry.gd    # list/instantiate/exists de templates (patrón coords.gd)
│   ├── tests/                  # run_tests.gd (unit headless)
│   └── runtime/                # autoload HerenRuntime (peer de juego)
├── scripts/                    # heren-build.bat, install_mcp.py, install_plugin.py, validate_plugin.bat
├── fixtures/empty_project/     # proyecto Godot mínimo para tests
├── docs/                       # API, INSTALL, ARCHITECTURE, TROUBLESHOOTING
└── .github/workflows/ci.yml    # CI (Rust + Godot headless + ruff)
```

## 13. Código de conducta / Code of Conduct

Este proyecto sigue el [Contributor Covenant](https://www.contributor-covenant.org/version/2/1/code_of_conduct/).

Gracias por contribuir. Herensuge vigila tu código. :v
