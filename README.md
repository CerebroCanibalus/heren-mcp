<div align="center">

![Heren Godot MCP Banner](assets/HerenGodotBanner.png)

# 🐉 Heren MCP

**Plus Ultra: the agent stops asking which tool to call and writes the code.**

Worker-first MCP server for Godot 4. Six tools. Transactional GDScript workers, anchored captures with diff, a live runtime peer, headless tests and export.

<p>
  <a href="https://github.com/CerebroCanibalus/heren-mcp/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/CerebroCanibalus/heren-mcp/ci.yml?branch=main&label=CI" alt="CI"></a>
  <img src="https://img.shields.io/badge/version-6.0.0-informational" alt="Version 6.0.0">
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="License MIT">
  <img src="https://img.shields.io/badge/Godot-4.5%2B-orange" alt="Godot 4.5 or newer">
</p>

<p>
  <a href="docs/API.md">API reference</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="https://github.com/CerebroCanibalus/heren-mcp/issues">Issues</a> ·
  <a href="README.es.md">Versión en español</a> ·
  <a href="https://ko-fi.com/general_beria">Ko-fi</a>
</p>

</div>

Heren connects a coding agent to a live Godot editor over MCP, plus an optional runtime peer inside the running game. The agent inspects the scene it is about to touch, writes a short GDScript worker against the real Godot API, and runs it inside the editor with a transactional safety net (parse check first, snapshot before saving, restore on failure). Every mutation returns a receipt with tiered coordinates, aggregates and, when requested, an anchored capture with a diff percentage. The same worker pattern runs inside the game through `target: "runtime"`, and two headless quality gates close the loop: the project test suite and the export build.

## Demo

<picture>
  <img src="assets/demo-capture.jpg" alt="Anchored capture of a CharacterBody3D in the Godot editor viewport, cropped to its projected bounds" width="300">
</picture>

This crop comes from a real run. A worker moved the body node, then `ctx.capture({"node": "./E2EComplex/Body"})` returned the editor viewport trimmed to the projected bounds of that node, together with its `screen_rect`. The same capture a step earlier produced a baseline, and the diff between both frames measured 93.2 percent. Coordinates alone would have told the agent the node moved. The anchored capture proves what the move looks like.

## How it compares

Figures come from each repository (December 2026). Check the source row before quoting a number.

| Capability | Coding-Solo<br>4.5k⭐ MIT | Hi-godot<br>868⭐ MIT | GoPeak<br>227⭐ MIT | Fennara<br>191⭐ MIT | Godot MCP Pro<br>473⭐ $15 | **Heren 6.0**<br>Rust ~10 MB MIT |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Operation mode | Headless CLI | Editor WS | `npx` + addon | Addon + daemon | Editor (paid) | **Live EditorPlugin + runtime peer** |
| Transactional code worker | ❌ | ❌ | ❌ (single tools) | ✅ patch-rerun | ✅ | **✅ snapshot + restore + receipt** |
| Live runtime (inspect, eval, input) | ❌ | ❌ (authoring only) | ✅ runtime addon | ❌ | ✅ record-replay | **✅ in-game autoload, same worker** |
| Anchored capture with diff | ❌ | screenshots | screenshots | screenshots | screenshots | **✅ cropped to projected AABB, diff %** |
| Headless tests | ❌ | ✅ write/run tests | ❌ | ❌ | ❌ | **✅ counts from the JUnit report** |
| Headless export | ❌ | ❌ | export checks | ❌ | ❌ | **✅ per preset, actionable errors** |
| Real undo/redo | ❌ | ❌ | ❌ | transactional | ❌ | **✅ EditorUndoRedoManager** |
| Proactive tiered coordinates | ❌ | ❌ | ❌ | ❌ | ❌ | **✅ tiers 0 to 4 on every receipt** |
| Token cost of steering | — | — | grouped tools (95+) | — | 175 tools declared | **✅ 35 tok/step + 60 tok/session** |
| Telemetry | opt-in | opt-out ⚠️ | none | none | yes | **none, always** |

Honest readings, in one line each:

- **Coding-Solo** remains the clean file-level reference when the editor stays closed.
- **GoPeak** covers runtime, LSP and DAP in one package. Its grouped catalog (95+ tools, 33 exposed by default) trades tokens for breadth.
- **Fennara** inspired the worker pattern here. Its in-editor chat dock and one-click client setup set the distribution bar.
- **Hi-godot/godot-ai** is the most starred editor-live server. Its opt-out telemetry sits poorly with a local-first tool.
- **Fulviuus/godot-mcp** works without the editor open and ships headless exports. Its 180+ tools cut against the token budget.
- **Heren** concentrates on the authoring loop: inspect, write a worker, verify with coordinates, capture and tests, then export. Breadth lives in GDScript, where the agent already writes fluently.

## Installation

You need Rust (to build the server) and Godot 4.5 or newer.

1. Clone and build.

   ```bash
   git clone https://github.com/CerebroCanibalus/heren-mcp.git
   cd heren-mcp
   cargo build --release
   ```

   The result is a single `target/release/heren-server.exe` (about 10 MB, no runtime dependencies).

2. Install the plugin into your Godot project.

   ```bash
   python scripts/install_plugin.py --project /path/to/your/game --force
   ```

   This copies `addons/heren/`, enables the plugin in `project.godot`, leaves the agent skill in `.opencode/skills/heren-godot/`, registers the runtime autoload, and appends three lines to your `.gitignore` (`addons/heren/`, `.heren/`, `.opencode/skills/heren-godot/`). The plugin is a local artifact of your machine, so shared repositories stay clean.

3. Register the server in your MCP client.

   ```bash
   python scripts/mcp_setup.py --client all
   ```

   Claude, Cursor, Windsurf and Codex configs get written directly (with a `.bak-heren` backup). OpenCode configs with comments are left untouched and the script prints the block to paste. VS Code, Zed and Cline receive a ready snippet.

Manual OpenCode configuration follows the same shape:

```jsonc
{
  "mcp": {
    "servers": {
      "heren": {
        "type": "local",
        "command": ["D:/path/to/heren-server.exe"],
        "codemode": true,
        "protocol": "legacy"
      }
    }
  }
}
```

Godot discovery is automatic. With no `GODOT_EXE` set, the launcher scans the usual install directories and picks the newest version it finds. `GODOT_EXE`, `GODOT_PATH`, a per-call `godot_path` argument and `HEREN_GODOT_SEARCH_DIRS` override that choice when a project needs a specific build.

## FAQ

**Does it work without the editor open?**
The first call with `project_path` launches the editor and waits inside the call until the plugin connects. Set `HEREN_AUTO_LAUNCH=0` to open Godot yourself first. Headless launches use `HEREN_HEADLESS=1`.

**What happens when a worker fails halfway?**
The scene on disk stays untouched. Workers run against a snapshot, saving only happens after `ctx.mark_modified()`, and a post-save validation restores the snapshot if the result is invalid. The receipt carries `ran: false`, the error and the worker path, so the next call patches the same file.

**What does it cost in context?**
The catalog is six tools. The companion skill advertises a 35-token description on every step, loads a 360-token body on invocation, and keeps the full worker reference in a file read only on demand. Server instructions add about 60 tokens per session.

**Which Godot versions are supported?**
Godot 4.5 and newer. The test suite and plugin graph are validated on 4.8, and the launcher auto-selects the newest executable it can find.

**Can agents from several clients share one server?**
Each client session spawns its own server process over stdio (the standard local setup). Editors and games register per project inside each server, so several projects can be open at once.

**Does it phone home?**
No. There is no telemetry, no account and no network access beyond localhost (the editor bridge) and whatever you run yourself.

## Configuration and troubleshooting

| Variable | Default | Effect |
|---|---|---|
| `GODOT_EXE` / `GODOT_PATH` | *(auto-detect)* | Forces a specific Godot executable |
| `HEREN_GODOT_SEARCH_DIRS` | — | Extra directories scanned for the newest Godot |
| `HEREN_HEADLESS` | `0` | `1` launches the editor with `--headless` |
| `HEREN_AUTO_LAUNCH` | `1` | `0` disables editor auto-launch |
| `HEREN_DEFAULT_PROJECT` | — | Fallback project when a call omits `project_path` |
| `HEREN_PLUGIN_SOURCE` | `addons/heren/` | Source of the plugin the server syncs into projects |

- The agent ignores the tools. In Code Mode the catalog hides behind `search({namespace: "heren"})`. The installed skill and the server instructions exist for exactly this; a fresh session is required after rebuilding the server, since the toolset loads at session start.
- protocol stays `legacy` on purpose. The stack answers `server/discover` (2026-07-28), and `legacy` keeps one server process per project directory, which matches the per-project editor isolation Heren maintains.
- Captures come back empty in headless runs. The texture of a headless viewport has no rendered frame, so `ctx.capture` reports an actionable error. Coordinates still work headless.
- The runtime peer stays silent. The game needs the `HerenRuntime` autoload (the installer registers it) and a reachable discovery file, or `heren/ws_port` set in ProjectSettings for exported builds. `health` reports `runtime_connected`.
- Unsaved work is never destroyed. If dirty scenes exist, relaunch paths refuse and explain. `HEREN_FORCE_RELAUNCH=1` overrides at your own risk.

## Architecture

```
+--------------------------------------------------------------+
| OpenCode / Claude / Cursor / Codex (MCP client)              |
+------------------------------+-------------------------------+
                               | stdio, NDJSON
+------------------------------v------------------------------+
| heren-server.exe (Rust on FlojoMCP, ~10 MB, no runtime)     |
| 6 tools, 2 resources, 2 prompts, truthful annotations     |
| WS server 127.0.0.1:9099+N, discovery .heren/server_port.json|
+-----------+-------------------------------+------------------+
            | WebSocket                     | WebSocket
+-----------v------------------+  +---------v------------------+
| EditorPlugin (Godot editor)  |  | HerenRuntime (in-game      |
| ws_client -> dispatcher ->   |  | autoload, opt-in peer)     |
| handlers (coords, validate,  |  | live inspect, ephemeral    |
| scene_script + capture, fs)  |  | workers, input, capture)   |
+------------------------------+  +----------------------------+
```

Call flow, step by step:

1. The client sends `tools/call` over stdio. The server resolves the project, finds the editor peer or launches it, and waits inside the call for the plugin to connect through the discovery file (polled every second by the plugin).
2. The call forwards over WebSocket to the right peer (editor by default, runtime with `target: "runtime"`).
3. The handler works against the live process. Scene edits go through the real undo system, file scans through the real EditorFileSystem, captures through the real viewport.
4. The receipt returns what changed (coords, aggregates, capture diff), so the agent verifies in that same call and skips the extra inspection round-trip.

There is no session tool. The connected editor is the session, the first call pays the launch cost, and later calls answer in milliseconds. Two peers can coexist per project (editor plus runtime), keyed by role in the registry.

An extra binary mode ships in the same executable: `heren-server.exe lsp-bridge` bridges stdio to the GDScript language server (port 6005) for OpenCode, with headless auto-launch and reconnection. See [docs/lsp-setup.md](docs/lsp-setup.md).

### The six tools

| # | Tool | Role |
|---|------|------|
| 1 | `health` | Server and editor status, dirty scenes, runtime peer, plugin diagnosis |
| 2 | `inspect` | Read-only tiered tree plus aggregates, editor or live runtime |
| 3 | `run_script` | Transactional GDScript worker with anchored capture feedback |
| 4 | `validate` | Scene/script/node/resource checks, headless test suite, headless export |
| 5 | `filesystem` | EditorFileSystem scan, import status and errors |
| 6 | `scene` | Open, create, save and list scenes |

Resources (`heren://guidelines`, `heren://status`) and prompts (`inspect_scene`, `verify_change`) round out the surface. Full contracts live in [docs/API.md](docs/API.md).

---

*"La técnica es una actividad compositora o destructora, violenta, y esto es lo que Aristóteles llamaba la poiesis, la poesía, precisamente."*

                                                  █   █                                             
                                                       █                                            
                                                              █           █                         
                                                          █  █  █  █                                
                                                ████████████    ███  ██                             
                                                █ █████████████████   █     █                       
                                        █   █████████████████████████████                           
                                         ███ ███████████████████████        █                       
                                            █████ ███████████████████ █ █    ██   █                 
                                           ███████████████████████████ █       █                    
                                          ██████████████████████████████     █ █                    
                                         ██████████ ██████████████████         █                    
                                       ██████████ ████████████████████                              
                                       ████████████████████████████████   █    █ █                  
                                         ███████████████████████████████                            
                                     ████    ███ ████  █          ██████   █  █  █                  
                            █               █ ██    █   ██████  █████████     █                     
                          █      ██████████  ███████   █      ████   ███     █                      
                         █     █             █                        ██ █       ██████             
                                                ██   █    █ ██████   █ ██  █ █  █ █    █            
                                               ███          █  ███████     ███████ █   █            
                              █       ███     █████  █    █ ██ ████████ ████  █ █████  █            
                          █      ████ ███    ███████ █████   ██ ████████  █████  ████ █             
                           █     ██ ████     ███████  █ ████████████████████ ██ █ ██ █              
                             █████     █     █████████████████████████████ █ █    █ █               
                           ██               █████████  ██████████████████    █████ █                
                        ██        ██████   ████████████ ███████████████████ █████ █                 
                   █  █████       █████ ████████████████████████████████    ██████                  
                  █ ██████          ██      ██████   ███ ███████████████  ██ ████                   
                 █ ██████      █████          █ ████████████████████████  █                         
                  ██████ ██████████████      ████████████████████████  █                          
              █   ██████  ███████         ███████████████████████  █                          
                   ███     ██████                         ████████████ █ █                          
                    ██  █   █████            █████████████ ██████████ █ ██                          
                     ██     ███████         ███████████████████████   ██                           
                             █████████         ███████████████████████   ██                           
                           ██████████████         ███████████████████ ██                            
                              ██████████████████████████████████  ██ ███                            
                                █  ███████████ █████████████    █ █ ███                             
                                    ████████████ █████████    ███  ████                             
                                 █   ████████████ █████████ ███   ████                              
                                  █   ████████████   ██ █   █   █████                               
                                      ██████████████      █   ███████                               
                                       ██████████████ ██    ████████                                
                                    █  ██████████████   ████████████                                
                                         ████████████████     ██████                                
                                         ████████████████        ███                                
                                          █████████████████      ██                                 
                                           ████████████████ █  ████                                 
                                              █████████████  ████                                 
                                                  █████████████  █                                  
                                                       ████████                                     
                                                       ████████                                     
                                                      █████████                                     
                                                     █████████                                      
                                                     ████████                                       
                                                    ███████                                         
                                                    ██████                                          
                                                    ████    —Gustavo Buenoφ                                     
                                                   ██ █                                             
                                                    █                                               

---

<div align="center">
☭ Por los obreros iberófonos del mundo ☭

† 🇪🇸 🇲🇽 🇦🇷 🇨🇴 🇨🇱 🇵🇪 🇻🇪 🇪🇨 🇬🇹 🇨🇺 🇧🇴 🇩🇴 🇭🇳 🇵🇾 🇸🇻 🇳🇮 🇨🇷 🇵🇦 🇺🇾 🇪🇶 🇵🇷 🇬🇶 🇵🇹 🇧🇷 🇲🇿 🇦🇴 🇨🇻 🇲🇴 🇬🇼 🇸🇹 🇹🇱 †

</div>

## Contributing · Security · License

Contributions follow the repo rules in [CONTRIBUTING.md](CONTRIBUTING.md). Every `.gd` change passes `scripts/validate_plugin.bat` (full graph compile plus the GDScript suite) before committing.

Security reports go through GitHub private vulnerability reporting on the repository (see [SECURITY.md](SECURITY.md)). The bridge listens on localhost only, and the server collects no telemetry.

MIT. See [LICENSE](LICENSE). Heren is an independent project, built with [FlojoMCP](https://github.com/CerebroCanibalus/flojomcp) on the official Rust MCP SDK (`rmcp`). Godot is a trademark of the Godot Foundation; this project is not affiliated with it.
