# Contributing to Heren MCP

Thank you for your interest in improving Heren MCP. This is the living guide for the
project: what we want you to contribute, how to do it, and what we expect in a PR.

> **Current state (v6.0, worker-first):** server in **Rust** (FlojoMCP) + plugin in
> **GDScript** (Godot 4.8+). Only **6 tools** (`health`, `inspect`, `run_script`,
> `validate`, `filesystem`, `scene`); capability is extended through GDScript
> workers, not new tools. The Python v3 bridge is archived in `archive/v3` — do
> not add Python code.

---

## 1. What we want you to contribute (in order of value)

As maintainers, this is what helps us most, from highest to lowest impact:

1. **Bug reports with a minimal repro.** A minimal Godot project + exact steps +
   logs (`HEREN_LOG_FILE`) + versions (OS, Rust, Godot, Heren). Worth more than a
   PR with code we cannot reproduce.
2. **New templates.** The template system is cross-cutting (any tool can instantiate
   them). Adding a `.tscn` + an entry in `metadata.json` + a test is the most
   useful contribution per line of code.
3. **Reusable worker examples.** Snippets that solve real tasks (animating a
   character, building a HUD, importing assets). They live in `docs/` or as recipes
   in the README.
4. **Documentation and translations.** The main README is English + `README.es.md`;
   `docs/API.es.md`, `docs/INSTALL.es.md` and `docs/ARCHITECTURE.md` are outdated
   (v4). Updating them is very valuable work.
5. **Tests.** Pure helpers in `addons/heren/tests/run_tests.gd` (GDScript) and
   parity/latency in `crates/heren-server/tests/` (Rust).
6. **Edge cases and captures.** If something breaks in your real project, a minimal
   `.tscn` that reproduces it is gold.
7. **Measured performance.** With before/after numbers and `cargo bench`.

## 2. What we do NOT want without prior discussion

- **New tools.** The worker-first model (6 tools) is a design decision. If you
  think a primitive is missing, open an issue first.
- **Broad refactors** or large-scale renames without justification.
- **Architecture changes** (new autoloads, new registries, sessions).
- **Dependency bumps** without a security or bug reason.
- **Public API changes** (tool names, actions, receipt fields) without an issue and
  without updating `docs/API.md` + `docs/API.es.md`.

## 3. How to contribute without coding

- Open an issue with a **minimal repro** (Godot project + steps).
- Improve documentation or translate (`README.es.md`, `docs/*.es.md`).
- Test a pre-release and report what breaks.
- Answer questions in Issues/Discussions.

## 4. Development setup

### Requirements

- Windows 10/11 (Linux/macOS partially supported, see README).
- Rust stable (MSRV **1.88**).
- Godot **4.8** (console exe on PATH or `GODOT_EXE`).
- Git.

### Clone and build

```bash
git clone https://github.com/CerebroCanibalus/heren-mcp.git
cd heren-mcp
scripts/heren-build.bat        # VsDevCmd + debug + test + release + clippy
# or directly:
cargo build --release
```

> `.cargo/config.toml` is **per-machine** (MSVC linker) and gitignored — do not
> version it.

### Validate the GDScript plugin

Requires the plugin installed in the fixture:

```bash
# 1. Sync plugin into the fixture (content-aware)
python scripts/install_plugin.py --project fixtures/empty_project --force

# 2. Headless graph: detects parse errors that break the WHOLE plugin
godot --headless --editor --path fixtures/empty_project --quit-after 6

# 3. GDScript unit tests (pure helpers)
godot --headless --path fixtures/empty_project --script res://addons/heren/tests/run_tests.gd

# 4. (optional) one-click validator
scripts/validate_plugin.bat
```

> **Golden rule:** a parse error in one handler breaks **the whole** plugin (the
> editor does not connect with no visible error). ALWAYS validate the headless
> graph after editing GDScript handlers. CI does this automatically.

### Rust tests

```bash
cargo test --all                  # unit + integration
cargo clippy --all -- -D warnings # lints (pedantic active)
cargo fmt --all -- --check        # format
```

## 5. Contribution flow

1. **Fork** and branch: `git checkout -b feat/my-contribution` (or `fix/`, `docs/`, `test/`).
2. **Small, focused changes.** One PR = one coherent change.
3. **Tests green** (Rust + GDScript + headless graph).
4. **Commits** with Conventional Commits (see §9).
5. **Update documentation** if you touch API, tools or behavior.
6. **PR** with a clear description and checklist (§10).

## 6. How to add a template (high priority)

The template system is **cross-cutting**: any tool can instantiate templates.
Hybrid model: `.tscn` templates + params by **canonical node name**. NEVER
generate the tree with GDScript code.

### The 3 files to touch

```
addons/heren/templates/<category>/my_template.tscn   # 1. the .tscn with canonical nodes
addons/heren/templates/metadata.json                 # 2. entry in the index
addons/heren/tests/run_tests.gd                      # 3. instantiation test
```

### Step 1 — The `.tscn` with canonical nodes

A normal template (2D Control or Node3D). Nodes the agent will customize have
canonical names (`Fill`, `Background`, `Label`, `Icon`, `Count`). Settable
properties are direct node properties (ColorRect `color`, Label `text`,
TextureRect `texture`). StyleBoxFlat goes in sub_resources (fine styling is done
via `ui/theme`).

### Step 2 — Entry in `metadata.json`

```json
{
  "name": "my_template",
  "category": "hud",
  "description": "What it does and which canonical nodes it exposes",
  "file": "hud/my_template.tscn",
  "params": [
    {"name": "color", "target": "Fill", "property": "color", "description": "Fill color"},
    {"name": "text", "target": ".", "property": "text", "description": "Target '.' = root"},
    {"name": "icon", "target": "Icon", "property": "texture", "resource": true, "description": "resource:true loads the res:// path"}
  ]
}
```

Rules for `params`:
- `target` → child node by path (`.` = root). `targets` (array) → same value to several nodes.
- `property` → direct node property. Theme overrides work
  (`theme_override_colors/font_color`).
- `resource: true` → the value is a `res://...` path loaded with `load()`.
- Values travel through the **coordinate system**: `{x,y}` → Vector2, `{r,g,b,a}` → Color.

### Step 3 — Instantiation test in `run_tests.gd`

```gdscript
func _test_my_template_instantiate() -> bool:
	var instance: Node = TemplateRegistryScript.instantiate("my_template", {
		"color": {"r": 0.9, "g": 0.2, "b": 0.2, "a": 1.0},
	})
	if instance == null:
		push_error("instantiate(my_template) = null")
		return false
	var fill: ColorRect = instance.get_node_or_null("Fill") as ColorRect
	if fill == null or not fill.color.is_equal_approx(Color(0.9, 0.2, 0.2, 1.0)):
		push_error("Fill not set")
		instance.free()
		return false
	instance.free()
	return true
```

Register it in `_init()` with
`_run("my_template instantiate", _test_my_template_instantiate)`.

> Template `.tscn` files are loaded directly as PackedScene (no import needed). A
> `.tscn` with a Parse Error breaks the whole graph — always validate.

## 7. How to add a worker example

Workers are the heart of the project. If you have a pattern that solves something
useful (animating a character, building a HUD, importing assets), share it:

1. Put it in `docs/` or as a snippet in the README with the full GDScript code.
2. Make sure it uses `ctx.ensure_unique_child_name()` before `add_child`,
   `ctx.own()`, `ctx.mark_modified()`, and `has_method()` for doubtful APIs.
3. If it uses anchored capture, mention `screen_rect` and `diff_vs_before_pct`.
4. Ideally, add a test in `run_tests.gd` if a pure helper is involved.

## 8. How to add a tool (only if agreed beforehand)

Tools are **primitives**. Only add one if a capability cannot be expressed with the
current workers. Requires a prior issue and consensus.

If approved, follow 4 layers:

### Step 1 — Schema in Rust (`crates/heren-server/src/server.rs`)

```rust
#[tool(description = "MyTool (v6): op1|op2 - description. ALL args optional (defaults by action).")]
async fn my_tool(
    action: String,
    project_path: Option<String>,
    // ... more Option<> args
) -> Result<Value, ToolError> {
    let proj = resolve_project(project_path.as_deref())?;
    // ...
}
```

All args except `action` are `Option<>` (the plugin applies defaults).

### Step 2 — Handler in GDScript (`addons/heren/handlers/`)

```gdscript
extends "res://addons/heren/handlers/heren_handler.gd"

func handle_my_tool(args: Dictionary) -> Dictionary:
    var action: String = args.get("action", "")
    match action:
        "op1":
            return _op1(args)
        "op2":
            return _op2(args)
        _:
            return _err("unknown action: " + action)
```

Errors ALWAYS return `_err("message")` → shape `{"ok": false, "error": ...}`.
Successes return `{"ok": true, ...}`.

### Step 3 — Register in `editor_plugin.gd` and `dispatcher.gd`

```gdscript
# editor_plugin.gd
const MyToolHandlersScript := preload("handlers/my_tool_handlers.gd")
var _my_tool_handlers: Node
# in _enter_tree:
_my_tool_handlers = MyToolHandlersScript.new()
_my_tool_handlers.set_editor_plugin(self)
add_child(_my_tool_handlers)
_dispatcher.register_handler("my_tool", _my_tool_handlers)
# in _exit_tree: queue_free + null
```

### Step 4 — Tests

- Rust: add the tool to `EXPECTED_TOOLS` in `tests/tools_parity.rs` (the test
  `all_tools_have_non_empty_descriptions` requires it).
- GDScript: add pure helpers to `addons/heren/tests/run_tests.gd` if applicable.
- Update `docs/API.md`, `docs/API.es.md`, `README.md` and `AGENTS.md`.

## 9. Style / Code Style

### Rust

- `cargo clippy --all -- -D warnings` (pedantic active).
- `cargo fmt --all` before committing.
- Errors with `thiserror`/`ToolError`, never `unwrap()` in production.
- `unsafe` only with a `SAFETY` comment.

### GDScript

- Tabs (Godot default), `snake_case` names, `_` for private methods.
- Every handler class extends `heren_handler.gd` and uses `_err()` for errors.
- Static typing always (see `AGENTS.md` §1).
- Comments in Spanish for complex logic.

### Commits

Conventional Commits:

```
feat(tool): add my_tool with ops op1/op2
fix(plugin): fix parse error in node_handlers
test(core): add benchmarks for list_tools
refactor(cleanup): phase X - description
docs: update CONTRIBUTING with tool guide
```

## 10. PR checklist

- [ ] `cargo test --all`, `cargo clippy -D warnings`, `cargo fmt --check` green
- [ ] Headless Godot graph without `SCRIPT ERROR|Parse Error`
- [ ] `godot --headless --path fixtures/empty_project --script res://addons/heren/tests/run_tests.gd` → `N passed, 0 failed`
- [ ] Tests added (Rust or GDScript) when applicable
- [ ] Documentation updated (`README.md`, `README.es.md`, `docs/API*.md`, `AGENTS.md`)
- [ ] No breaking changes without justification
- [ ] Clear PR description: what, why, and how to test

## 11. Reporting bugs / Reporting Bugs

Search [Issues](https://github.com/CerebroCanibalus/heren-mcp/issues) first.

```markdown
**Description:** short description

**Steps to reproduce:** 1. ... 2. ...

**Expected:** ... **Actual:** ...

**Environment:**
- OS: Windows 11 / Ubuntu 22.04
- Rust: stable (rustc --version)
- Godot: 4.8-stable
- Heren MCP version: 6.0.0

**Logs:** (use HEREN_LOG_FILE=...) and **MCP configuration:**
```

## 12. Project structure / Project Structure

```
heren-mcp/
├── crates/heren-server/        # Rust server (src/: editor, launcher, pure, registry, server, ws_plugin_server)
│   ├── src/pure.rs             # pure helpers + tests
│   ├── src/constants.rs        # constants (port, timeouts)
│   └── tests/                  # tools_parity, tool_latency, registry_mutability, ws_plugin
├── addons/heren/               # Godot plugin (SOURCE OF TRUTH)
│   ├── handlers/               # heren_handler.gd (base) + domain handlers
│   ├── templates/              # prefabricated .tscn + metadata.json (cross-cutting system)
│   ├── template_registry.gd    # list/instantiate/exists of templates (coords.gd pattern)
│   ├── tests/                  # run_tests.gd (headless unit)
│   └── runtime/                # HerenRuntime autoload (game peer)
├── scripts/                    # heren-build.bat, install_mcp.py, install_plugin.py, validate_plugin.bat
├── fixtures/empty_project/     # minimal Godot project for tests
├── docs/                       # API, INSTALL, ARCHITECTURE, TROUBLESHOOTING
└── .github/workflows/ci.yml    # CI (Rust + Godot headless + ruff)
```

## 13. Code of Conduct / Code of Conduct

This project follows the [Contributor Covenant](https://www.contributor-covenant.org/version/2/1/code_of_conduct/).

Thank you for contributing. Herensuge watches your code. :v
