# Nombre del idioma tal como aparece en el selector.
language-name = Español

app-title = Ajedrez

action-new-game = Nueva partida
action-undo = Deshacer
action-redo = Rehacer
action-flip = Girar tablero

status-white-to-move = Juegan las blancas
status-black-to-move = Juegan las negras
status-white-in-check = Jaque: juegan las blancas
status-black-in-check = Jaque: juegan las negras
status-white-wins = Jaque mate: ganan las blancas
status-black-wins = Jaque mate: ganan las negras
status-stalemate = Tablas por ahogado
status-insufficient-material = Tablas por material insuficiente
status-threefold-repetition = Tablas por triple repetición
status-fifty-moves = Tablas por la regla de los 50 movimientos

action-analysis = Análisis
analysis-lines = Líneas
analysis-progress = Profundidad { $depth } · { $speed } kn/s
analysis-mate-white = Mate de las blancas en { $moves }
analysis-mate-black = Mate de las negras en { $moves }

engine-error = No se pudo iniciar el motor: { $error }
engine-exited = El motor se ha cerrado. Comprueba que la ruta sea la de un motor UCI.

action-open = Abrir…
action-save = Guardar
action-paste = Pegar FEN o PGN
action-cancel = Cancelar

games-title = Elige una partida ({ $count })

notice-saved = Guardada en { $path }
error-read = No se pudo leer: { $error }
error-write = No se pudo guardar: { $error }
error-no-games = No contiene ninguna partida.
error-many-games = Ese archivo contiene varias partidas y se perderían. Elige otro nombre.
error-position = La posición inicial (FEN) no es válida.
error-variant = Variante no compatible: { $variant }
error-illegal-move = Jugada no válida: { $move }. Se ha cargado hasta ahí.
error-paste = El portapapeles no contiene un FEN ni un PGN.

action-save-as = Guardar como…
action-play = Jugar contra el motor…
action-quit = Salir
action-copy-fen = Copiar FEN
action-copy-pgn = Copiar PGN
action-settings = Ajustes…
action-previous = Jugada anterior
action-next = Jugada siguiente
action-start-position = Ir al principio
action-end-position = Ir al final
action-shortcuts = Atajos de teclado
action-start = Jugar
action-apply = Aplicar
action-discard = No guardar
action-save-file = Guardar…
action-close = Cerrar
action-resign = Abandonar
action-offer-draw = Ofrecer tablas
action-take-back = Retirar jugada
action-analyze-game = Analizar partida
action-rematch = Otra partida

menu-game = Partida
menu-edit = Edición
menu-view = Ver
menu-help = Ayuda

moves-empty = Todavía no hay jugadas.
moves-empty-hint = Mueve una pieza, abre un PGN o juega contra el motor.
player-human = Jugador
captured-hint = Valor de las piezas capturadas: { $value }

play-title = Jugar contra el motor
play-side = Juegas con
side-white = Blancas
side-black = Negras
side-random = Al azar
play-strength = Fuerza
strength-level = Nivel
strength-elo = Elo
strength-level-hint = De 0, el más fácil, a 20, la fuerza máxima.
strength-elo-hint = Fuerza aproximada en puntos Elo.
play-time = Tiempo
time-none = Sin reloj
time-hint = Minutos por jugador + segundos por jugada.
play-position = Empezar en
position-initial = Posición inicial
position-current = Posición del tablero
position-current-disabled = El tablero ya está en la posición inicial o la partida ha terminado.

settings-title = Ajustes
settings-language = Idioma
settings-theme = Tema
theme-system = Sistema
theme-light = Claro
theme-dark = Oscuro
settings-engine = Motor UCI
settings-engine-hint = Ruta del programa, por ejemplo /usr/bin/stockfish.
settings-engine-missing = No existe ningún programa en esa ruta.

unsaved-title = ¿Guardar los cambios de la partida?
unsaved-title-quit = ¿Guardar la partida antes de salir?
unsaved-text = La partida { $white } – { $black } tiene cambios sin guardar.
unsaved-warning = Si no la guardas, los perderás y no se pueden recuperar.
resign-title = ¿Abandonar la partida?
resign-text = Contará como una derrota.
shortcuts-title = Atajos de teclado

status-your-turn = Te toca mover
status-thinking = { $engine } está pensando…
notice-draw-declined = { $engine } no acepta las tablas
notice-copied-fen = FEN copiado
notice-copied-pgn = PGN copiado
take-back-disabled = Solo se puede sin reloj y después de haber movido.
offer-draw-disabled = Solo en tu turno, después de que mueva el motor, y una vez por jugada.

result-white-wins = Ganan las blancas
result-black-wins = Ganan las negras
result-draw = Tablas
result-interrupted = Partida interrumpida
reason-checkmate = Por jaque mate
reason-resignation = Por abandono
reason-time = Por tiempo
reason-time-draw = Se acabó el tiempo, pero el rival no puede dar mate
reason-agreement = Por acuerdo

action-edit = Editar posición
action-done = Listo
action-analyze = Analizar

edit-title = Editar posición
edit-tool-move = Mover
edit-tool-erase = Borrar
edit-hint = Elige una pieza y haz clic en el tablero, o arrástrala. El clic derecho quita piezas.
edit-initial = Posición inicial
edit-clear = Vaciar tablero
edit-turn = Mueven
edit-castling-white = Enroque blanco
edit-castling-black = Enroque negro
edit-castling-disabled = El rey y la torre tienen que estar en su casilla inicial.
edit-en-passant = Captura al paso
edit-en-passant-none = Ninguna
edit-en-passant-disabled = Ningún peón puede capturar al paso en esta posición.
edit-error-kings = Tiene que haber un rey de cada color.
edit-error-pawns = No puede haber peones en la primera ni en la última fila.
edit-error-check = El bando que no mueve está en jaque.
edit-error-impossible-check = Ese jaque no puede darse en una partida.
edit-error-material = Hay más piezas de las posibles.
error-paste-fen = El portapapeles no contiene un FEN.

action-review = Revisar partida…
action-start-review = Revisar
action-annotate = Anotar partida
action-close-review = Cerrar revisión

review-title = Revisar partida
review-text = El motor analiza cada jugada de la línea principal y señala los errores.
review-by-depth = Por profundidad
review-by-time = Por tiempo
review-depth-hint = Más profundidad es más fiable, pero tarda más.
review-time-hint = Por jugada. En total, unos { $time } minutos.
review-progress = Revisando la partida: { $done } de { $total }
review-accuracy = Precisión
review-inaccuracy = Imprecisión
review-mistake = Error
review-blunder = Error grave
review-best = Mejor ({ $score }): { $line }
review-hint = Elige una jugada marcada para ver qué había mejor.
review-annotate-hint = Añade a la partida los errores, las evaluaciones y las mejores jugadas, para guardarlos en el PGN.
review-annotated = Partida anotada
notice-annotated = Anotaciones añadidas. Guarda la partida para conservarlas.

action-practice = Practicar finales…
action-hint = Ver pista
action-repeat = Repetir
action-next-endgame = Siguiente final

endgames-title = Practicar finales
endgames-text = Juegas sin reloj contra el motor a su fuerza máxima.
endgames-progress = Resueltos: { $done } de { $total }
endgame-level-basic = Básicos
endgame-level-intermediate = Intermedios
endgame-level-advanced = Avanzados
endgame-goal-win = Ganar
endgame-goal-draw = Tablas

practice-win = Objetivo: ganar por jaque mate.
practice-draw = Objetivo: hacer tablas, o aguantar { $moves } jugadas sin quedar perdido.
practice-solved = ✔ ¡Conseguido!
practice-failed = No conseguido

endgame-ladder = Mate con dos torres
endgame-ladder-hint = Una torre cierra una fila y la otra da jaque en la siguiente. Se turnan hasta el borde.
endgame-queen = Mate con la dama
endgame-queen-hint = Encierra al rey con la dama a salto de caballo de él y acerca tu rey. Cuidado con el ahogado.
endgame-rook = Mate con una torre
endgame-rook-hint = La torre corta el paso al rey y el tuyo se pone enfrente. Da jaque cuando estén cara a cara.
endgame-pawn-win = Rey y peón: ganar la oposición
endgame-pawn-win-hint = El rey va delante del peón. Guarda el avance del peón para que le toque mover al rival con los reyes enfrentados.
endgame-pawn-draw = Rey y peón: defender
endgame-pawn-draw-hint = Quédate delante del peón. Si tienes que retroceder, hazlo en línea recta para tomar la oposición cuando avance el rey.
endgame-wrong-bishop = Alfil y peón de torre: defender
endgame-wrong-bishop-hint = El alfil no controla la casilla de coronación. Lleva tu rey a esa esquina y no salgas.
endgame-queen-pawn = Dama contra peón en séptima
endgame-queen-pawn-hint = Con jaques, obliga al rey a ponerse delante de su peón. En ese momento, acerca tu rey.
endgame-lucena = Posición de Lucena
endgame-lucena-hint = Aleja al rey con un jaque y sube la torre a la cuarta fila. Servirá de puente para tapar los jaques.
endgame-philidor = Posición de Philidor
endgame-philidor-hint = Mantén la torre en la sexta fila. Cuando el peón avance a ella, baja la torre y da jaques por detrás.
endgame-triangulation = Triangulación
endgame-triangulation-hint = Vuelve a la misma posición pero con el turno del rival: tu rey da un rodeo de tres jugadas y el suyo solo puede en dos.
endgame-bishops = Mate con dos alfiles
endgame-bishops-hint = Los alfiles juntos forman una barrera. Con ayuda del rey, lleva al rival a una esquina.
endgame-bishop-knight = Mate con alfil y caballo
endgame-bishop-knight-hint = El mate solo se fuerza en una esquina del color del alfil. Tienes 50 jugadas.
