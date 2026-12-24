# Ajedrez — funcionalidades mínimas (v1)

Aplicación gráfica en Rust para jugar y analizar partidas de ajedrez con Stockfish.

## 1. Tablero y reglas

- Tablero gráfico: se mueve arrastrando la pieza o con dos clics, y puede girarse para ver la partida desde las negras.
- Valida todas las reglas: enroque, captura al paso, coronación con elección de pieza, jaque mate, ahogado, triple repetición y regla de los 50 movimientos.
  - La triple repetición y los 50 movimientos dan tablas automáticamente, sin reclamarlas; también el material insuficiente.
- Muestra la última jugada, el jaque y las casillas a las que se puede mover la pieza.
- Permite deshacer y rehacer jugadas.
- Junto al nombre de cada jugador se ven las piezas que ha capturado y la suma de su valor (peón 1, caballo y alfil 3, torre 5, dama 9).
  - Corresponden a la posición que se está mirando y se cuentan desde la posición inicial de la partida.

## 2. Editor de posición

- Modo edición: colocar, mover y quitar piezas libremente desde una paleta con las 12 piezas.
- Botones para vaciar el tablero, poner la posición inicial y girar el tablero.
- Configurar a quién le toca mover, los derechos de enroque y la casilla de captura al paso.
- Validar la posición antes de salir del modo edición: un rey de cada color, ningún peón en la primera ni en la última fila y que el bando que no mueve no esté en jaque.
  - Tampoco se aceptan más piezas de las posibles ni jaques que no pueden darse en una partida, porque el motor puede fallar con ellos.
- Un clic coloca la pieza elegida, arrastrar la mueve y el clic derecho la quita. También se puede pegar un FEN, aunque su posición no sea válida, para corregirla.
- La partida no cambia hasta terminar la edición; si la posición queda igual, se conserva con sus jugadas.
- Desde la posición editada se puede:
  - analizarla con el motor (análisis en vivo, sección 4);
  - jugar contra Stockfish a partir de ella (sección 3);
  - copiar su FEN al portapapeles.

## 3. Jugar contra Stockfish

- Antes de empezar se elige el color (blancas, negras o al azar) y el nivel: `Skill Level` del 0 al 20, o un Elo con `UCI_LimitStrength`.
- Control de tiempo opcional, o sin reloj.
- Se puede abandonar, ofrecer tablas o empezar desde una posición FEN o editada.
- La partida se puede pasar a análisis en cuanto termina.
- El reloj empieza a correr después de la primera jugada. Sin reloj, el motor piensa 1 segundo por jugada.
- Se puede retirar la última jugada propia si se juega sin reloj.
- El motor acepta tablas si va peor, o si la posición está igualada a partir de la jugada 30.
- Durante la partida se pueden mirar las jugadas anteriores, pero el análisis está desactivado.

### Practicar finales

- Lista de 12 finales básicos, intermedios y avanzados, cada uno con su objetivo: ganar o hacer tablas.
- Se juegan sin reloj contra el motor a su fuerza máxima; se pueden retirar jugadas y pedir una pista.
- Al terminar dice si se ha logrado. Los de tablas también valen si se aguantan 20 jugadas sin quedar perdido.
- Los finales resueltos se guardan en los ajustes. Un ejercicio no cuenta como partida sin guardar.
- Funciona sin conexión.

## 4. Análisis en vivo

- Barra de ventaja y evaluación numérica, en peones o como "mate en N".
- Las 1 a 5 mejores líneas del motor (MultiPV), escritas en notación algebraica.
- Una flecha en el tablero con la mejor jugada.
- Botón para activar o pausar el análisis, además de la profundidad alcanzada y la velocidad del motor.
- Al pausar el análisis se cierra el proceso del motor, para liberar su memoria.
- El análisis se recalcula solo cada vez que te mueves por la partida.

## 5. Partidas en PGN

- Abrir un archivo `.pgn`. Si contiene varias partidas, se elige una de una lista.
- Avanzar y retroceder jugada a jugada con las flechas del teclado, o saltar a una jugada concreta desde la lista.
- Variantes: si juegas otra jugada en mitad de la partida se crea una rama nueva sin perder la original.
- Guardar la partida en PGN con sus cabeceras, variantes y comentarios.
- Pegar un FEN o un PGN desde el portapapeles, que funciona con cliphist.
- Guardar no sobrescribe un archivo que contenga varias partidas, para no perder las demás.
- Si una jugada del PGN no es válida, se avisa y se carga la línea hasta ahí.

## 6. Revisión automática

- Analiza la partida entera a la profundidad o el tiempo por jugada que elijas.
- Marca cada jugada como imprecisión (?!), error (?) o error grave (??) según cuánto empeore la evaluación.
- Calcula la precisión de cada jugador.
- Dibuja una gráfica de la evaluación a lo largo de la partida; al hacer clic en un punto, salta a esa jugada.
- Muestra la mejor jugada que había en cada error.
- Puede guardar las anotaciones dentro del PGN: las marcas como NAG, las evaluaciones como `[%eval …]` y la mejor línea como variante.
- Las marcas dependen de cuánto baja la probabilidad de ganar del que mueve: 5 puntos es imprecisión, 10 error y 15 error grave. La mejor jugada del motor nunca se marca.
- La precisión usa la fórmula de Lichess.
- Se revisa la línea principal, con un solo motor a la vez: mientras tanto el análisis en vivo está desactivado.

## 7. Idiomas

- La interfaz está en español e inglés desde la v1.
- Por defecto usa el idioma del sistema (`LANG`/`LC_MESSAGES`). Si ese idioma no está disponible, usa inglés.
- El idioma se puede cambiar desde los ajustes de la aplicación sin reiniciarla.
- Cada idioma es un archivo de traducción (formato Fluent `.ftl`, crate `fluent`):
  - Los idiomas incluidos van dentro del binario: `locales/es/ajedrez.ftl` y `locales/en/ajedrez.ftl`.
  - Para añadir un idioma sin recompilar, basta con dejar su archivo en `~/.local/share/ajedrez/locales/<código>/ajedrez.ftl`. La aplicación lo detecta al arrancar.
  - Si a una traducción le falta un texto, se muestra en inglés.
- Se traduce todo el texto de la interfaz: menús, diálogos, mensajes y las etiquetas de la revisión (imprecisión, error, error grave).
- La notación algebraica (SAN) y el PGN siempre usan las letras inglesas (K, Q, R, B, N), como manda el estándar. Las piezas se muestran como figuras, así que no dependen del idioma.

## 8. Interfaz

- Barra de menús con todas las acciones y sus atajos; F1 muestra la lista de atajos.
- Antes de perder jugadas sin guardar (partida nueva, abrir, pegar, jugar o salir) se pregunta si guardar, no guardar o cancelar.
  - El aviso dice de qué partida se trata, y «No guardar» va aparte y en rojo para no pulsarlo por error.
- Los diálogos se cierran con Escape y su acción principal responde a Intro.
- Tema claro, oscuro o el del sistema.
  - El del sistema toma los colores del escritorio (Nord, Catppuccin Frappé o cualquier otro que se añada), también para el tablero, y cambia al momento con el comando `tema`.
  - El nombre del tema se lee de `~/.local/state/tema` y sus colores de `~/.local/share/temas/paleta`. Si no existen, se usa el claro o el oscuro.
- Las piezas son las figuras «cburnett» (GPLv2+), dibujadas al tamaño exacto de la casilla con `resvg`.

## Fuera de la v1 (para más adelante)

- Base de datos de partidas, libro de aperturas y bases de finales (tablebases Syzygy).
- Conexión con Lichess, ejercicios tácticos y entrenamiento de aperturas.

## Requisitos técnicos

- **Interfaz gráfica:** `eframe`/`egui`, compilado con `default-features = false` y solo los features `glow` y `wayland`. Sin X11.
- Wayland nativo. Sin GTK, Qt, X11, XWayland, Electron ni Node. Hay que comprobar con `cargo tree` que ninguna dependencia los trae. Los diálogos de archivos no deben usar GTK: usar un selector propio o `rfd` con el portal xdg (`xdg-portal`), revisando antes su árbol de dependencias.
- **Lógica de ajedrez:** `shakmaty` (reglas, FEN y SAN) y `pgn-reader` (lectura de PGN).
- **Motor:** Stockfish (AUR `stockfish`), que la aplicación lanza como proceso aparte y con el que se comunica por UCI. La ruta del motor es configurable.
- **Diálogos de archivo:** `rfd` solo con el feature `xdg-portal`.
- **Portapapeles:** `egui-winit` con el feature `smithay-clipboard`. El feature `clipboard` de `eframe` no se usa porque trae X11.
- **Ajustes:** la ruta del motor, el número de líneas, el idioma, el tema y las últimas opciones de juego y de revisión se guardan en `~/.config/ajedrez/ajedrez.conf` (líneas `clave = valor`).
- **Idiomas:** `fluent` / `fluent-bundle` con archivos `.ftl`.
- **Consumo de memoria:** el mínimo posible. No se debe cargar ningún recurso innecesario.
