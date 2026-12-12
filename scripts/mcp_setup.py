"""mcp-setup: registra heren-server en la config MCP del cliente elegido.

Clientes con escritura segura (JSON/TOML plano): claude (~/.claude.json),
cursor (~/.cursor/mcp.json), windsurf (~/.codeium/windsurf/mcp_config.json),
codex (~/.codex/config.toml, seccion [mcp_servers.heren]).
OpenCode (~/.config/opencode/opencode.jsonc): solo edita si el fichero es
JSON plano parseable; si tiene comentarios JSONC, imprime el snippet para
pegar a mano (nunca rompe un config comentado).
El resto (vscode, zed, cline): snippet pegable.

Uso:
    python scripts/mcp_setup.py [--client claude|cursor|windsurf|codex|opencode|all]
                                [--exe PATH] [--dry-run] [--home DIR]
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_EXE = REPO_ROOT / "target" / "release" / "heren-server.exe"
SERVER_NAME = "heren"


def _entry(exe: Path) -> dict:
    return {"command": str(exe), "args": []}


def _setup_json_client(
    name: str, cfg_path: Path, exe: Path, dry_run: bool
) -> tuple[bool, str]:
    if cfg_path.exists():
        try:
            data = json.loads(cfg_path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, UnicodeDecodeError, OSError) as e:
            return (
                False,
                f"{name}: {cfg_path} no es JSON valido ({e}); snippet manual abajo",
            )
        if not isinstance(data, dict):
            return (
                False,
                f"{name}: {cfg_path} no es un objeto JSON; snippet manual abajo",
            )
    else:
        data = {}
    servers = data.setdefault("mcpServers", {})
    if not isinstance(servers, dict):
        return (
            False,
            f"{name}: mcpServers no es objeto en {cfg_path}; snippet manual abajo",
        )
    changed = servers.get(SERVER_NAME) != _entry(exe)
    servers[SERVER_NAME] = _entry(exe)
    if dry_run:
        return True, f"{name}: {'escribiria' if changed else 'ya estaba'} -> {cfg_path}"
    if changed:
        if cfg_path.exists():
            cfg_path.with_name(cfg_path.name + ".bak-heren").write_text(
                cfg_path.read_text(encoding="utf-8"), encoding="utf-8"
            )
        cfg_path.parent.mkdir(parents=True, exist_ok=True)
        cfg_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    return True, f"{name}: {'escrito' if changed else 'sin cambios'} -> {cfg_path}"


def _setup_opencode(home: Path, exe: Path, dry_run: bool) -> tuple[bool, str]:
    cfg_path = home / ".config" / "opencode" / "opencode.jsonc"
    snippet = (
        '{\n  "mcp": {\n    "servers": {\n'
        '      "heren": {\n        "type": "local",\n'
        f'        "command": ["{exe}"],\n'
        '        "codemode": true,\n        "protocol": "legacy"\n'
        "      }\n    }\n  }\n}"
    )
    if not cfg_path.exists():
        if dry_run:
            return True, f"opencode: crearia {cfg_path} (dry-run)"
        cfg_path.parent.mkdir(parents=True, exist_ok=True)
        cfg_path.write_text(
            '{\n  "$schema": "https://opencode.ai/config.json",\n' + snippet[1:],
            encoding="utf-8",
        )
        return True, f"opencode: creado -> {cfg_path}"
    text = cfg_path.read_text(encoding="utf-8", errors="replace")
    try:
        data = json.loads(text)
    except (json.JSONDecodeError, UnicodeDecodeError, OSError):
        return True, (
            "opencode: config con comentarios (JSONC) -> pega este bloque en "
            f'{cfg_path} bajo "mcp"."servers":\n{snippet}'
        )
    if not isinstance(data, dict):
        return True, f"opencode: snippet manual:\n{snippet}"
    servers = data.setdefault("mcp", {}).setdefault("servers", {})
    entry = {
        "type": "local",
        "command": [str(exe)],
        "codemode": True,
        "protocol": "legacy",
    }
    changed = servers.get(SERVER_NAME) != entry
    servers[SERVER_NAME] = entry
    if dry_run:
        return (
            True,
            f"opencode: {'escribiria' if changed else 'ya estaba'} -> {cfg_path}",
        )
    if changed:
        cfg_path.with_name(cfg_path.name + ".bak-heren").write_text(
            text, encoding="utf-8"
        )
        cfg_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    return True, f"opencode: {'escrito' if changed else 'sin cambios'} -> {cfg_path}"


def _setup_codex(home: Path, exe: Path, dry_run: bool) -> tuple[bool, str]:
    cfg_path = home / ".codex" / "config.toml"
    exe_toml = str(exe).replace("\\", "/")
    section = f'[mcp_servers.{SERVER_NAME}]\ncommand = "{exe_toml}"\nargs = []\n'
    if cfg_path.exists() and f"[mcp_servers.{SERVER_NAME}]" in cfg_path.read_text(
        encoding="utf-8", errors="replace"
    ):
        return True, f"codex: seccion ya presente -> {cfg_path}"
    if dry_run:
        return True, f"codex: anadiria seccion -> {cfg_path}"
    cfg_path.parent.mkdir(parents=True, exist_ok=True)
    prefix = ""
    if cfg_path.exists():
        prefix = cfg_path.read_text(encoding="utf-8", errors="replace")
        if not prefix.endswith("\n"):
            prefix += "\n"
        cfg_path.with_name(cfg_path.name + ".bak-heren").write_text(
            prefix, encoding="utf-8"
        )
    cfg_path.write_text(prefix + "\n" + section, encoding="utf-8")
    return True, f"codex: seccion anadida -> {cfg_path}"


def _snippet_only(name: str, exe: Path) -> tuple[bool, str]:
    entry = json.dumps({SERVER_NAME: _entry(exe)}, indent=2)
    return True, f"{name}: pega esto en tu config MCP:\n{entry}"


def main() -> None:
    ap = argparse.ArgumentParser(description="Registra heren-server en clientes MCP")
    ap.add_argument(
        "--client",
        action="append",
        default=[],
        help="claude|cursor|windsurf|codex|opencode|vscode|zed|cline|all (repetible)",
    )
    ap.add_argument("--exe", default=str(DEFAULT_EXE), help="ruta a heren-server.exe")
    ap.add_argument("--home", default=None, help="home override (tests)")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    exe = Path(args.exe).resolve()
    if not exe.exists():
        print(
            f"WARNING: exe no existe aun: {exe} (compila con cargo build --release)",
            file=sys.stderr,
        )
    home = Path(args.home).resolve() if args.home else Path.home()

    clients = [c.lower() for c in args.client] or ["all"]
    if "all" in clients:
        clients = [
            "claude",
            "cursor",
            "windsurf",
            "codex",
            "opencode",
            "vscode",
            "zed",
            "cline",
        ]

    ok_all = True
    for client in clients:
        if client == "claude":
            ok, msg = _setup_json_client(
                "claude", home / ".claude.json", exe, args.dry_run
            )
        elif client == "cursor":
            ok, msg = _setup_json_client(
                "cursor", home / ".cursor" / "mcp.json", exe, args.dry_run
            )
        elif client == "windsurf":
            ok, msg = _setup_json_client(
                "windsurf",
                home / ".codeium" / "windsurf" / "mcp_config.json",
                exe,
                args.dry_run,
            )
        elif client == "codex":
            ok, msg = _setup_codex(home, exe, args.dry_run)
        elif client == "opencode":
            ok, msg = _setup_opencode(home, exe, args.dry_run)
        elif client in ("vscode", "zed", "cline"):
            ok, msg = _snippet_only(client, exe)
        else:
            ok, msg = False, f"cliente desconocido: {client}"
        ok_all = ok_all and ok
        print(("OK: " if ok else "SKIP: ") + msg)
    sys.exit(0 if ok_all else 1)


if __name__ == "__main__":
    main()
