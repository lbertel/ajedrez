# Name of the language as shown in the selector.
language-name = English

app-title = Chess

action-new-game = New game
action-undo = Undo
action-redo = Redo
action-flip = Flip board

status-white-to-move = White to move
status-black-to-move = Black to move
status-white-in-check = Check: White to move
status-black-in-check = Check: Black to move
status-white-wins = Checkmate: White wins
status-black-wins = Checkmate: Black wins
status-stalemate = Draw by stalemate
status-insufficient-material = Draw by insufficient material
status-threefold-repetition = Draw by threefold repetition
status-fifty-moves = Draw by the 50-move rule

action-analysis = Analysis
analysis-lines = Lines
analysis-progress = Depth { $depth } · { $speed } kn/s
analysis-mate-white = White mates in { $moves }
analysis-mate-black = Black mates in { $moves }

engine-error = Could not start the engine: { $error }
engine-exited = The engine has quit. Check that the path points to a UCI engine.

action-open = Open…
action-save = Save
action-paste = Paste FEN or PGN
action-cancel = Cancel

games-title = Choose a game ({ $count })

notice-saved = Saved to { $path }
error-read = Could not read: { $error }
error-write = Could not save: { $error }
error-no-games = It does not contain any games.
error-many-games = That file contains several games, which would be lost. Choose another name.
error-position = The starting position (FEN) is not valid.
error-variant = Unsupported variant: { $variant }
error-illegal-move = Illegal move: { $move }. Loaded up to that point.
error-paste = The clipboard does not contain a FEN or a PGN.

action-save-as = Save as…
action-play = Play against the engine…
action-quit = Quit
action-copy-fen = Copy FEN
action-copy-pgn = Copy PGN
action-settings = Settings…
action-previous = Previous move
action-next = Next move
action-start-position = Go to the start
action-end-position = Go to the end
action-shortcuts = Keyboard shortcuts
action-start = Play
action-apply = Apply
action-discard = Don’t save
action-save-file = Save…
action-close = Close
action-resign = Resign
action-offer-draw = Offer draw
action-take-back = Take back
action-analyze-game = Analyze game
action-rematch = Play again

menu-game = Game
menu-edit = Edit
menu-view = View
menu-help = Help

moves-empty = No moves yet.
moves-empty-hint = Move a piece, open a PGN or play against the engine.
player-human = Player
captured-hint = Value of the captured pieces: { $value }

play-title = Play against the engine
play-side = You play
side-white = White
side-black = Black
side-random = Random
play-strength = Strength
strength-level = Level
strength-elo = Elo
strength-level-hint = From 0, the easiest, to 20, full strength.
strength-elo-hint = Approximate strength in Elo points.
play-time = Time
time-none = No clock
time-hint = Minutes per player + seconds per move.
play-position = Start from
position-initial = Initial position
position-current = Board position
position-current-disabled = The board is already in the initial position or the game is over.

settings-title = Settings
settings-language = Language
settings-theme = Theme
theme-system = System
theme-light = Light
theme-dark = Dark
settings-engine = UCI engine
settings-engine-hint = Path to the program, for example /usr/bin/stockfish.
settings-engine-missing = There is no program at that path.

unsaved-title = Save the changes to the game?
unsaved-title-quit = Save the game before quitting?
unsaved-text = The game { $white } – { $black } has unsaved changes.
unsaved-warning = If you don’t save it, they will be lost and can’t be recovered.
resign-title = Resign the game?
resign-text = It will count as a loss.
shortcuts-title = Keyboard shortcuts

status-your-turn = Your turn
status-thinking = { $engine } is thinking…
notice-draw-declined = { $engine } declines the draw
notice-copied-fen = FEN copied
notice-copied-pgn = PGN copied
take-back-disabled = Only without a clock and after you have moved.
offer-draw-disabled = Only on your turn, after the engine has moved, and once per move.

result-white-wins = White wins
result-black-wins = Black wins
result-draw = Draw
result-interrupted = Game interrupted
reason-checkmate = By checkmate
reason-resignation = By resignation
reason-time = On time
reason-time-draw = Time ran out, but the opponent cannot checkmate
reason-agreement = By agreement

action-edit = Edit position
action-done = Done
action-analyze = Analyze

edit-title = Edit position
edit-tool-move = Move
edit-tool-erase = Erase
edit-hint = Choose a piece and click on the board, or drag it. Right-click removes pieces.
edit-initial = Initial position
edit-clear = Clear board
edit-turn = To move
edit-castling-white = White castling
edit-castling-black = Black castling
edit-castling-disabled = The king and the rook must be on their initial squares.
edit-en-passant = En passant
edit-en-passant-none = None
edit-en-passant-disabled = No pawn can capture en passant in this position.
edit-error-kings = There must be one king of each color.
edit-error-pawns = There cannot be pawns on the first or last rank.
edit-error-check = The side not to move is in check.
edit-error-impossible-check = That check cannot happen in a game.
edit-error-material = There are more pieces than possible.
error-paste-fen = The clipboard does not contain a FEN.

action-review = Review game…
action-start-review = Review
action-annotate = Annotate game
action-close-review = Close review

review-title = Review game
review-text = The engine analyzes every move of the main line and points out the errors.
review-by-depth = By depth
review-by-time = By time
review-depth-hint = More depth is more reliable, but takes longer.
review-time-hint = Per move. About { $time } minutes in total.
review-progress = Reviewing the game: { $done } of { $total }
review-accuracy = Accuracy
review-inaccuracy = Inaccuracy
review-mistake = Mistake
review-blunder = Blunder
review-best = Best ({ $score }): { $line }
review-hint = Choose a marked move to see what was better.
review-annotate-hint = Adds the errors, evaluations and best moves to the game, to save them in the PGN.
review-annotated = Game annotated
notice-annotated = Annotations added. Save the game to keep them.
