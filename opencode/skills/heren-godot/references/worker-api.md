# Worker API (ctx) — referencia bajo demanda

Worker: `@tool extends RefCounted`, `func run(ctx)`. Sin `ctx.mark_modified()` no hay guardado; cualquier error → escena intacta (snapshot+restore).

## ctx

| Método | Uso |
|---|---|
| `get_scene_root()` / `set_scene_root(n)` | raíz de trabajo (devuelve bool) |
| `get_scene_path()` / `is_read_only()` | path res:// · modo inspect |
| `own(node)` | owner=raíz para empaquetar en el .tscn (¡tras `add_child`!) |
| `ensure_unique_child_name(parent, name)` | ÚSALE antes de `add_child`: nombre duplicado → `@Clase@ID` silencioso |
| `instance_scene(parent, path, name)` | instancia externa (ExtResource) |
| `template(name, params, parent=null)` | templates del registry (`addons/heren/templates/*.tscn`) |
| `get_node_or_null(path)` · `find_nodes_by_name(name)` | paths relativos a la raíz (`./X/Y`); null si no existe |
| `remove_node(path)` · `clear_children(node)` | borrado seguro |
| `coords(node, tier=1)` | coords del sistema único (tiers 0-4, pureza 2D/3D) |
| `log(msg)` · `error(msg)` | `error` aborta el worker (escena intacta) |
| `output(key, value)` | datos extra en el receipt |
| `snapshot_subtree(path, tier=1)` | adjunta subárbol al receipt (`coords.subtrees[]`); prohibido en read-only |

## Captura anclada (feedback visual)

`ctx.capture({"node": "./Ruta", "max_size": 512, "annotate": true})` — foto del viewport del editor recortada al AABB del nodo (proyectado con la cámara del editor), JPEG en el receipt como bloque de imagen + `visual{anchor{screen_rect,camera,projected}, path, diff_vs_before_pct?}`.

- **Baseline/diff**: la PRIMERA captura de cada ancla (escena+nodo) guarda baseline en el handler; las siguientes traen `diff_vs_before_pct`. `{"baseline": true}` resetea. Ojo: dos capturas **en el mismo worker** leen el mismo frame (diff 0 falso) — el diff útil es entre llamadas (frames ya redibujados).
- Sin nodo → viewport completo. Sin cámara/editor → `ok:false` accionable, nunca crash.
- Úsala para verificar materiales/composición; para posiciones, el texto de `coords` basta y cuesta menos.

## Runtime (target=runtime)

`inspect`/`run_script` aceptan `target:"runtime"` (defecto `editor`): mismo worker contra el **juego en curso** vía autoload `HerenRuntime` (el instalador lo registra en project.godot). Sin juego → error `runtime_no_conectado` accionable. En runtime no hay save/transacción (mutaciones efímeras) y el ctx añade: `press_action(accion, pressed)`, `call_method(path, metodo, args)`, `capture()` contra el viewport del juego. `health` reporta `runtime_connected`.

## Gotchas

- Todo nodo creado: `add_child` → `ctx.own(n)` → al final `ctx.mark_modified()`.
- Animación: tracks `position_3d|rotation_3d|scale_3d`, path `"Nodo:propiedad"` relativo al `root_node` del player; rotación = Quaternion normalizado (Vector3 no convierte).
- Skeleton3D: `add_bone()` no existe en 4.x — valida con `has_method()`.
- El receipt trae `coords`+agregados del resultado: verifica ahí antes de re-inspectar.
