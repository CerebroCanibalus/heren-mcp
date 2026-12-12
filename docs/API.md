# API Reference — Heren MCP 6.0

Heren es un MCP worker-first para Godot: el agente escribe **workers GDScript**
que se ejecutan contra el editor vivo (transaccionalmente) en vez de llamar a
decenas de tools verbosas. Superficie pública: **6 tools** + 2 resources + 2 prompts.

El editor conectado **es** la sesión: el primer tool call con `project_path`
lanza el editor si hace falta y espera a que conecte (sin reintentos manuales).

## Tools

| Tool | Qué hace | Params clave |
|---|---|---|
| `health` | Estado del server y del editor (versiones, dirty, runtime conectado); `diagnose=true` ejecuta el debugger de integridad del plugin | `project_path?`, `godot_path?`, `diagnose?` |
| `inspect` | Vista READ-ONLY: árbol recursivo + coords por tiers (0-4) + agregados (huesos, animaciones, materiales, luces, audio, cámaras). `target:"runtime"` inspecciona el juego en vivo | `project_path`, `scene_path?`, `tier=1`, `depth=-1`, `expand_scene?`, `target?` |
| `run_script` | Ejecuta un worker `@tool extends RefCounted, func run(ctx)` — parse-check previo, snapshot+restore si falla, save solo si `ctx.mark_modified()`. Contrato: `ran:false` = el worker falló y la escena quedó intacta (itera con el `script_path` devuelto) | `project_path`, `scene_path?`, `code?`, `script_path?`, `mode=edit|inspect`, `save?`, `target?` |
| `validate` | Diagnósticos inline (`parse_hints`) y puertas de calidad (abajo) | `action`, paths, `dir?`, `framework?`, `preset?`, `output_path?` |
| `filesystem` | EditorFileSystem: `scan` (fuerza rescan), `status`, `import_errors`, `exists`, `import` | `action`, `paths?`, `path?`, `timeout_seconds?`, `max_items?` |
| `scene` | `open` \| `create` \| `save` \| `list` (abiertas). Sin `scene_path`, open/save usan el contexto del editor | `action`, `scene_path?`, `output_path?`, `root_type?`, `root_name?`, `instance_scene?`, `instance_current?` |

### `validate` por acción

| Acción | Qué hace |
|---|---|
| `scene` | Validación estructural de la escena (`scene_path`) |
| `script` / `scripts` | Compila con el editor (`reload`) y devuelve `parse_hints` inline; `scripts` = bulk del proyecto |
| `node` / `resource` | Validación de nodo / recurso por path |
| `tests` | Corre la suite headless y devuelve conteos del reporte (JUnit/RESULT), no del exit code: GUT (`framework:"gut"`), gdUnit4 (`"gdunit"`, con `--ignoreHeadlessMode`), runner script (`"script"`; `script_path` o `tests/run_tests.gd`). `framework:"auto"` detecta por addons presentes. Sin tests ejecutados → error, nunca verde falso |
| `export` | Build headless `--export-release <preset> <output>`. Params opcionales `preset` (defecto: primero de `export_presets.cfg`) y `output_path`. Errores accionables si faltan presets/templates |

### Workers (`run_script`)

```gdscript
@tool
extends RefCounted
func run(ctx):
    var root = ctx.get_scene_root()
    var n := MeshInstance3D.new()
    n.name = ctx.ensure_unique_child_name(root, "Caja")
    root.add_child(n)
    ctx.own(n)              # owner=raíz para empaquetar en el .tscn
    ctx.capture({"node": "./Caja", "annotate": true})  # feedback visual anclado
    ctx.mark_modified()     # sin esto no se guarda nada
```

API `ctx` completa y reglas (ownership, captura con diff, runtime): ver el
resource `heren://guidelines` o `references/worker-api.md` de la skill instalada.

### Runtime (`target:"runtime"`)

Con el autoload `HerenRuntime` registrado (lo hace el instalador), el juego en
curso es un peer más: `inspect` devuelve el árbol vivo y `run_script` ejecuta
workers efímeros contra él (sin save; `press_action`/`call_method` disponibles).
Sin juego conectado, error `runtime_no_conectado`.

## Resources

| URI | Contenido |
|---|---|
| `heren://guidelines` | Guía worker-first: API `ctx`, captura anclada, runtime |
| `heren://status` | JSON: versión y peers conectados por rol/proyecto |

## Prompts (comandos `/heren:<nombre>` en OpenCode)

| Prompt | Uso |
|---|---|
| `inspect_scene(scene_path)` | Inspecciona sin mutar y resume la escena |
| `verify_change(target)` | Valida el cambio y corre la suite (`validate tests`) |

## Annotations

Las tools declaran hints veraces (spec 2025-11-25): lecturas puras
(`inspect`/`validate`/`health`) con `readOnlyHint=true`; `run_script` con
`destructiveHint=true`. Son hints para permisos del cliente, no garantías.

## Instalación

```bash
python scripts/install_plugin.py --project <proyecto-godot> --force
python scripts/mcp_setup.py --client all   # registra el server en tus clientes MCP
```

El instalador copia el plugin a `addons/heren/`, deja la skill en
`.opencode/skills/heren-godot/`, registra el autoload runtime y añade al
`.gitignore` del proyecto: `addons/heren/`, `.heren/`,
`.opencode/skills/heren-godot/` (artefactos locales de esta máquina).

Config OpenCode (snippet): server `heren` con `codemode: true` y
`"protocol": "legacy"` (el stack rmcp 3 habla discover 2026-07-28, pero el
aislamiento por proyecto con `legacy` evita pooling entre directorios).
Sin `GODOT_EXE` seteado, el launcher elige el Godot más nuevo encontrable;
`GODOT_EXE`/`GODOT_PATH`/`HEREN_GODOT_SEARCH_DIRS` fuerzan otra.
