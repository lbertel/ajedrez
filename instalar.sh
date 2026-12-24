#!/bin/sh
# Instala o actualiza la aplicación solo para el usuario actual, sin sudo.
# Para quitarla: cargo uninstall ajedrez, y borrar los dos archivos de abajo.
set -eu
cd "$(dirname "$0")"

datos="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="${CARGO_HOME:-$HOME/.cargo}/bin/ajedrez"

cargo install --locked --path . --root "${CARGO_HOME:-$HOME/.cargo}"
install -Dm644 dist/ajedrez.svg "$datos/icons/hicolor/scalable/apps/ajedrez.svg"
# Ruta completa: la sesión gráfica puede no tener ~/.cargo/bin en el PATH.
mkdir -p "$datos/applications"
sed "s|@BIN@|$bin|" dist/ajedrez.desktop > "$datos/applications/ajedrez.desktop"
echo "Instalado: $bin"
