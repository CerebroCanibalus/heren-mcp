<div align="center">

![Heren Godot MCP Banner](assets/HerenGodotBanner.png)

# 🐉 Heren MCP

**Plus Ultra: el agente deja de preguntar qué herramienta llamar y escribe el código.**

Servidor MCP worker-first para Godot 4. Seis tools. Workers GDScript transaccionales, capturas ancladas con diff, peer runtime en vivo, tests y export headless.

<p>
  <a href="https://github.com/CerebroCanibalus/heren-mcp/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/CerebroCanibalus/heren-mcp/ci.yml?branch=main&label=CI" alt="CI"></a>
  <img src="https://img.shields.io/badge/version-6.0.0-informational" alt="Versión 6.0.0">
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="Licencia MIT">
  <img src="https://img.shields.io/badge/Godot-4.5%2B-orange" alt="Godot 4.5 o superior">
</p>

<p>
  <a href="docs/API.md">Referencia de la API</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="https://github.com/CerebroCanibalus/heren-mcp/issues">Issues</a> ·
  <a href="README.md">English version</a> ·
  <a href="https://ko-fi.com/general_beria">Ko-fi</a>
</p>

</div>

Heren conecta un agente de código con un editor de Godot en vivo mediante MCP, más un peer runtime opcional dentro del juego en curso. El agente inspecciona la escena que va a tocar, escribe un worker GDScript corto contra la API real de Godot y lo ejecuta dentro del editor con red transaccional (parseo previo, snapshot antes de guardar, restauración si algo falla). Cada mutación devuelve un receipt con coordenadas por tiers, agregados y, cuando se pide, una captura anclada con porcentaje de diff. El mismo patrón de worker corre dentro del juego con `target: "runtime"`, y dos puertas de calidad headless cierran el ciclo: la suite de tests del proyecto y el build de exportación.

## Demo

<picture>
  <img src="assets/demo-capture.jpg" alt="Captura anclada de un CharacterBody3D en el viewport del editor de Godot, recortada a sus límites proyectados" width="300">
</picture>

Este recorte viene de una ejecución real. Un worker movió el nodo cuerpo y después `ctx.capture({"node": "./E2EComplex/Body"})` devolvió el viewport del editor recortado a los límites proyectados de ese nodo, junto con su `screen_rect`. La misma captura un paso antes había guardado una baseline, y la diferencia entre ambos frames midió 93,2 por ciento. Las coordenadas solas le dirían al agente que el nodo se movió. La captura anclada prueba cómo se ve el movimiento.

## Comparativa

Las cifras vienen de cada repositorio (diciembre de 2026). Verifica la fila en la fuente antes de citar un número.

| Capacidad | Coding-Solo<br>4.5k⭐ MIT | Hi-godot<br>868⭐ MIT | GoPeak<br>227⭐ MIT | Fennara<br>191⭐ MIT | Godot MCP Pro<br>473⭐ $15 | **Heren 6.0**<br>Rust ~10 MB MIT |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Modo de operación | CLI headless | Editor WS | `npx` + addon | Addon + daemon | Editor (pago) | **EditorPlugin en vivo + peer runtime** |
| Worker de código transaccional | ❌ | ❌ | ❌ (tools sueltas) | ✅ patch-rerun | ✅ | **✅ snapshot + restore + receipt** |
| Runtime en vivo (inspect, eval, input) | ❌ | ❌ (solo authoring) | ✅ addon runtime | ❌ | ✅ record-replay | **✅ autoload in-game, mismo worker** |
| Captura anclada con diff | ❌ | screenshots | screenshots | screenshots | screenshots | **✅ recorte a AABB proyectado, diff %** |
| Tests headless | ❌ | ✅ escribe/corre tests | ❌ | ❌ | ❌ | **✅ conteos del reporte JUnit** |
| Export headless | ❌ | ❌ | checks de export | ❌ | ❌ | **✅ por preset, errores accionables** |
| Undo/redo real | ❌ | ❌ | ❌ | transaccional | ❌ | **✅ EditorUndoRedoManager** |
| Coordenadas proactivas por tiers | ❌ | ❌ | ❌ | ❌ | ❌ | **✅ tiers 0 a 4 en cada receipt** |
| Coste de steering en tokens | — | — | tools agrupadas (95+) | — | 175 tools declaradas | **✅ 35 tok/step + 60 tok/sesión** |
| Telemetría | opt-in | opt-out ⚠️ | ninguna | ninguna | sí | **ninguna, siempre** |

Lecturas honestas, una línea por proyecto:

- **Coding-Solo** sigue siendo la referencia limpia a nivel de fichero cuando el editor permanece cerrado.
- **GoPeak** cubre runtime, LSP y DAP en un solo paquete. Su catálogo agrupado (95+ tools, 33 expuestas por defecto) cambia tokens por cobertura.
- **Fennara** inspiró el patrón worker aquí. Su dock de chat in-editor y su setup en un clic marcan el listón en distribución.
- **Hi-godot/godot-ai** es el servidor editor-live con más estrellas. Su telemetría opt-out encaja mal con una herramienta local-first.
- **Fulviuus/godot-mcp** funciona sin editor abierto y trae exports headless. Sus 180+ tools van contra el presupuesto de tokens.
- **Heren** se concentra en el ciclo de autoría: inspeccionar, escribir un worker, verificar con coordenadas, captura y tests, después exportar. La cobertura vive en GDScript, donde el agente ya escribe con fluidez.

## Instalación

Necesitas Rust (para compilar el server) y Godot 4.5 o superior.

1. Clona y compila.

   ```bash
   git clone https://github.com/CerebroCanibalus/heren-mcp.git
   cd heren-mcp
   cargo build --release
   ```

   El resultado es un único `target/release/heren-server.exe` (unos 10 MB, sin dependencias de runtime).

2. Instala el plugin en tu proyecto de Godot.

   ```bash
   python scripts/install_plugin.py --project /ruta/a/tu/juego --force
   ```

   Esto copia `addons/heren/`, habilita el plugin en `project.godot`, deja la skill del agente en `.opencode/skills/heren-godot/`, registra el autoload runtime y añade tres líneas al `.gitignore` de tu proyecto (`addons/heren/`, `.heren/`, `.opencode/skills/heren-godot/`). El plugin es un artefacto local de tu máquina, así que los repos compartidos quedan limpios.

3. Registra el server en tu cliente MCP.

   ```bash
   python scripts/mcp_setup.py --client all
   ```

   Las configs de Claude, Cursor, Windsurf y Codex se escriben directamente (con backup `.bak-heren`). Las configs de OpenCode con comentarios quedan intactas y el script imprime el bloque para pegar. VS Code, Zed y Cline reciben un snippet listo.

La configuración manual en OpenCode sigue la misma forma:

```jsonc
{
  "mcp": {
    "servers": {
      "heren": {
        "type": "local",
        "command": ["D:/ruta/a/heren-server.exe"],
        "codemode": true,
        "protocol": "legacy"
      }
    }
  }
}
```

La detección de Godot es automática. Sin `GODOT_EXE` seteado, el launcher escanea los directorios de instalación habituales y elige la versión más nueva que encuentra. `GODOT_EXE`, `GODOT_PATH`, el argumento `godot_path` por llamada y `HEREN_GODOT_SEARCH_DIRS` fuerzan otra elección cuando un proyecto necesita una build concreta.

## FAQ

**¿Funciona sin el editor abierto?**
La primera llamada con `project_path` lanza el editor y espera dentro de la llamada hasta que el plugin conecta. Con `HEREN_AUTO_LAUNCH=0` abres Godot tú mismo primero. Los launches headless usan `HEREN_HEADLESS=1`.

**¿Qué pasa cuando un worker falla a mitad?**
La escena en disco queda intacta. Los workers corren contra un snapshot, el guardado solo ocurre tras `ctx.mark_modified()` y una validación posterior restaura el snapshot si el resultado es inválido. El receipt trae `ran: false`, el error y la ruta del worker, así que la siguiente llamada parchea el mismo fichero.

**¿Cuánto cuesta en contexto?**
El catálogo son seis tools. La skill acompañante anuncia una descripción de 35 tokens en cada step, carga un cuerpo de 360 tokens al invocarse y guarda la referencia completa del worker en un fichero leído solo bajo demanda. Las instructions del server añaden unos 60 tokens por sesión.

**¿Qué versiones de Godot soporta?**
Godot 4.5 en adelante. La suite de tests y el grafo del plugin se validan en 4.8, y el launcher auto-selecciona el ejecutable más nuevo que encuentra.

**¿Pueden varios clientes compartir un server?**
Cada sesión de cliente levanta su propio proceso de server por stdio (la configuración local estándar). Editores y juegos se registran por proyecto dentro de cada server, así que varios proyectos pueden estar abiertos a la vez.

**¿Envía datos a algún sitio?**
No. Sin telemetría, sin cuentas y sin red más allá de localhost (el puente con el editor) y lo que ejecutes tú mismo.

## Configuración y troubleshooting

| Variable | Default | Efecto |
|---|---|---|
| `GODOT_EXE` / `GODOT_PATH` | *(auto)* | Fuerza un ejecutable de Godot concreto |
| `HEREN_GODOT_SEARCH_DIRS` | — | Directorios extra donde buscar el Godot más nuevo |
| `HEREN_HEADLESS` | `0` | `1` lanza el editor con `--headless` |
| `HEREN_AUTO_LAUNCH` | `1` | `0` deshabilita el auto-launch del editor |
| `HEREN_DEFAULT_PROJECT` | — | Proyecto por defecto cuando una llamada omite `project_path` |
| `HEREN_PLUGIN_SOURCE` | `addons/heren/` | Fuente del plugin que el server sincroniza en los proyectos |

- El agente ignora las tools. En Code Mode el catálogo vive tras `search({namespace: "heren"})`. La skill instalada y las instructions del server existen exactamente para esto; tras recompilar el server hace falta sesión nueva, porque el toolset se carga al inicio de la sesión.
- `protocol` se queda en `legacy` a propósito. El stack responde `server/discover` (2026-07-28), y `legacy` mantiene un proceso de server por directorio de proyecto, que encaja con el aislamiento por proyecto que mantiene Heren.
- Las capturas vuelven vacías en ejecuciones headless. La textura de un viewport headless no tiene frame renderizado, así que `ctx.capture` devuelve un error accionable. Las coordenadas siguen funcionando en headless.
- El peer runtime permanece en silencio. El juego necesita el autoload `HerenRuntime` (el instalador lo registra) y un fichero discovery alcanzable, o `heren/ws_port` en ProjectSettings para builds exportadas. `health` reporta `runtime_connected`.
- El trabajo sin guardar nunca se destruye. Con escenas dirty, las rutas de relanzamiento se niegan y lo explican. `HEREN_FORCE_RELAUNCH=1` lo fuerza bajo tu responsabilidad.

## Arquitectura

```
+--------------------------------------------------------------+
| OpenCode / Claude / Cursor / Codex (cliente MCP)             |
+------------------------------+-------------------------------+
                               | stdio, NDJSON
+------------------------------v------------------------------+
| heren-server.exe (Rust sobre FlojoMCP, ~10 MB, sin runtime)  |
| 6 tools, 2 resources, 2 prompts, annotations veraces        |
| WS server 127.0.0.1:9099+N, discovery .heren/server_port.json|
+-----------+-------------------------------+------------------+
            | WebSocket                     | WebSocket
+-----------v------------------+  +---------v------------------+
| EditorPlugin (editor Godot)  |  | HerenRuntime (autoload     |
| ws_client -> dispatcher ->   |  | in-game, peer opt-in)      |
| handlers (coords, validate,  |  | inspect vivo, workers      |
| scene_script+capture, fs)    |  | efimeros, input, captura   |
+------------------------------+  +----------------------------+
```

Flujo de una llamada, paso a paso:

1. El cliente envía `tools/call` por stdio. El server resuelve el proyecto, encuentra el peer del editor (o lo lanza) y espera dentro de la llamada a que el plugin conecte mediante el fichero discovery (que el plugin sondea cada segundo).
2. La llamada se reenvía por WebSocket al peer correcto (editor por defecto, runtime con `target: "runtime"`).
3. El handler trabaja contra el proceso vivo. Las ediciones de escenas pasan por el sistema undo real, los escaneos de ficheros por el EditorFileSystem real y las capturas por el viewport real.
4. El receipt devuelve qué cambió (coords, agregados, diff de captura), así que el agente verifica en esa misma llamada y se ahorra el round-trip extra de inspección.

No hay tool de sesión. El editor conectado es la sesión, la primera llamada paga el coste de launch y las siguientes responden en milisegundos. Dos peers pueden coexistir por proyecto (editor más runtime), indexados por rol en el registry.

El mismo binario trae un modo extra: `heren-server.exe lsp-bridge` puentea stdio con el language server de GDScript (puerto 6005) para OpenCode, con auto-launch headless y reconexión. Ver [docs/lsp-setup.md](docs/lsp-setup.md).

### Las seis tools

| # | Tool | Rol |
|---|------|------|
| 1 | `health` | Estado server+editor, escenas dirty, peer runtime, diagnóstico del plugin |
| 2 | `inspect` | Árbol tiered read-only más agregados, editor o runtime en vivo |
| 3 | `run_script` | Worker GDScript transaccional con feedback de captura anclada |
| 4 | `validate` | Chequeos scene/script/node/resource, suite headless y export headless |
| 5 | `filesystem` | Scan, estado e import del EditorFileSystem |
| 6 | `scene` | Open, create, save y list de escenas |

Los resources (`heren://guidelines`, `heren://status`) y los prompts (`inspect_scene`, `verify_change`) completan la superficie. Los contratos completos viven en [docs/API.md](docs/API.md).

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

## Contribuir · Seguridad · Licencia

Las contribuciones siguen las reglas del repo en [CONTRIBUTING.md](CONTRIBUTING.md). Todo cambio en `.gd` pasa `scripts/validate_plugin.bat` (compilación completa del grafo más la suite GDScript) antes de commitear.

Los reportes de seguridad van por el reporte privado de vulnerabilidades de GitHub en el repositorio (ver [SECURITY.md](SECURITY.md)). El puente escucha solo en localhost y el server no recoge telemetría.

MIT. Ver [LICENSE](LICENSE). Heren es un proyecto independiente, construido con [FlojoMCP](https://github.com/CerebroCanibalus/flojomcp) sobre el SDK oficial de MCP en Rust (`rmcp`). Godot es una marca de la Godot Foundation; este proyecto no tiene afiliación con ella.
