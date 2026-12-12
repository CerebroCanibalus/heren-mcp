---
name: Heren Godot
description: Godot (.tscn/.gd, escenas, nodos): usar MCP heren — inspect + worker GDScript, nunca editar escenas a mano.
---

# Heren: Godot vía MCP

En Code Mode: `search({namespace:"heren"})`, luego `tools.heren.*`. Siempre `project_path` primero (auto-lanza el editor).

Flujo: `health` → `inspect` (ver antes de tocar) → `run_script` (worker transaccional) → `validate`.

```js
tools.heren.inspect({project_path, scene_path:"res://x.tscn", tier:1})
tools.heren.run_script({project_path, scene_path:"res://x.tscn", code:`@tool
extends RefCounted
func run(ctx):  # API Godot real; ctx.mark_modified() para guardar
    ...`})
tools.heren.validate({action:"scene"|"script"|"tests", project_path, scene_path|script_path})
```

- Contrato: si el worker falla, la escena queda intacta (`ran:false`); itera parchando el `script_path` devuelto. Receipt trae `coords`: verifica ahí, sin re-inspect.
- Assets recién copiados: `filesystem {action:"scan"}` antes de usarlos.
- Nunca `.tscn`/`.tres` a mano; `.gd` sí editable (+`validate`). `ctx.ensure_unique_child_name()` antes de `add_child`; APIs dudosas con `has_method()`.
- Worker complejo (animación, esqueletos, templates, captura visual): leer `references/worker-api.md`.
