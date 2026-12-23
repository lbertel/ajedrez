# ajedrez — aplicación de ajedrez para jugar y analizar (Rust)

Aplicación gráfica nativa para jugar contra Stockfish y analizar partidas. Responder siempre en español.

## Especificación (leer antes de programar)

- `FUNCIONALIDADES.md`: funcionalidades de la v1. Son:
  - tablero y reglas;
  - editor de posición;
  - jugar contra Stockfish;
  - análisis en vivo;
  - PGN;
  - revisión automática;
  - idiomas.

Si una decisión cambia la especificación, actualizar `FUNCIONALIDADES.md` en el mismo commit.

## Reglas no negociables (sistema del usuario: CachyOS + niri, Wayland)

- **Interfaz gráfica:** `eframe`/`egui` con `default-features = false` y solo los features `glow` y `wayland`.
- **Prohibido en todo el árbol de dependencias:** GTK (ninguna versión), Qt, X11/XWayland, Electron, Node.
  - Después de añadir o actualizar crates, comprobarlo con `cargo tree` y buscar `gtk`, `gdk`, `qt`, `x11`, `xcb`, `xkbcommon-x11`, `webkit`.
- **Diálogos de archivo** (abrir y guardar PGN): a través del portal xdg (`xdg-desktop-portal-termfilechooser` está instalado) o propios, nunca con GTK.
- **Memoria:** el mínimo consumo posible.
- **Toolchain:** Rust del usuario (`~/.cargo/bin`). No instalar paquetes del sistema sin pedir confirmación.

## Decisiones tomadas

- **Lógica de ajedrez:** `shakmaty` (reglas, FEN y SAN) y `pgn-reader`.
- **Motor:** Stockfish 19, ya instalado desde AUR en `/usr/bin/stockfish` (compilado con `x86-64-bmi2`).
  - Se comunica por UCI como proceso aparte.
  - La ruta del motor es configurable.
  - El nivel se ajusta con `Skill Level` o con `UCI_LimitStrength` + `UCI_Elo`. El análisis usa `MultiPV`.
- **Idiomas:** español e inglés con Fluent (`.ftl`).
  - Para añadir un idioma sin recompilar, su archivo va en `~/.local/share/ajedrez/locales/<código>/ajedrez.ftl`.
  - SAN y PGN siempre con las letras inglesas (K, Q, R, B, N).
- **Portapapeles:** pegar FEN y PGN; el usuario usa cliphist.

## Orden de trabajo sugerido

1. Tablero egui y reglas con `shakmaty`; mover piezas y deshacer.
2. Cliente UCI con Stockfish (proceso, `uci`/`isready`/`position`/`go`/`stop`) y análisis en vivo.
3. Árbol de jugadas con variantes, y PGN (leer y guardar).
4. Jugar contra Stockfish.
5. Editor de posición.
6. Revisión automática y gráfica de evaluación.
7. Idiomas desde el principio: ningún texto de la interfaz escrito directamente en el código.
