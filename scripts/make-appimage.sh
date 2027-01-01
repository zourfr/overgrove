#!/bin/sh
# Packs the Linux build into an AppImage: one file, nothing installed, nothing asked
# for but the base system. Run it on a Linux machine after `cargo build --release`,
# or let the Linux workflow call it. linuxdeploy gathers the shared libraries.
set -e
cd "$(dirname "$0")/.."

NAME=Overgrove
DIR=AppDir
APPIMAGE_ARCH="${APPIMAGE_ARCH:-x86_64}"

if [ ! -f target/release/overgrove ]; then
    echo "target/release/overgrove is missing. Build it first: cargo build --release" >&2
    exit 1
fi

rm -rf "$DIR"
mkdir -p "$DIR/usr/bin" "$DIR/usr/share/icons/hicolor/256x256/apps" "$DIR/usr/share/applications"
cp target/release/overgrove "$DIR/usr/bin/overgrove"
cp assets/overgrove.png "$DIR/usr/share/icons/hicolor/256x256/apps/overgrove.png"

cat > "$DIR/usr/share/applications/overgrove.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Overgrove
GenericName=Minecraft Launcher
Comment=A light Minecraft launcher
Exec=overgrove
Icon=overgrove
Categories=Game;
Terminal=false
StartupWMClass=Overgrove
EOF

if [ ! -x linuxdeploy ]; then
    wget -qO linuxdeploy "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$APPIMAGE_ARCH.AppImage"
    chmod +x linuxdeploy
fi
./linuxdeploy --appdir "$DIR" --output appimage

# linuxdeploy names the file after the desktop entry, e.g. Overgrove-<arch>.AppImage.
ls -la "$NAME"-*.AppImage
