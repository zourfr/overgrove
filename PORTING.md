# Overgrove on Linux

Written 1 January 2027. This branch makes Overgrove run natively on Linux: no Wine, no
virtual machine. It is a first stage, and this page says exactly what works, what does
not, and why.

## What is on Linux already

The **launching engine** (`core/`) builds and runs natively on Linux. That is everything
below the window: instances, versions and metadata, downloads with their checksums, Java
detection and Mojang's runtimes, accounts and sign-in, vanilla, Fabric, Quilt, Forge and
NeoForge, starting and watching the game, hosting servers for friends, server pings,
Realms, Modrinth packs, imports from other launchers, backups, skins and Discord presence.

`cargo test --manifest-path core/Cargo.toml` runs the engine's tests on Linux, and the
Linux workflow runs them on every push. `cargo build --release` makes an `overgrove`
binary; without the interface it starts and explains where things stand.

## What is Windows-only still

The **interface** (`src/`) is one piece, drawn directly: a borderless window on Win32, a
Direct3D 11 renderer, Direct2D text and shapes, UI Automation for screen readers. None of
that exists on Linux, so the binary on Linux is the engine alone. Bringing the interface
over is a project of its own: a window and input layer (winit or X11/Wayland directly), a
renderer (wgpu would stand in for Direct3D 11, with the eleven HLSL shaders translated),
and text. Until then, `src/main.rs` compiles its modules for Windows only and the Linux
build carries the engine.

The **Horizon** loader downloads Horizon's own Windows builds; on Linux it stays
unavailable until Horizon ships a build of its own. **Bedrock** comes from Microsoft
Store and only exists on Windows; the engine answers accordingly.

## What the engine does differently on Linux

| Instead of | Linux uses |
|---|---|
| `%APPDATA%\Overgrove` | `$XDG_DATA_HOME/Overgrove`, usually `~/.local/share/Overgrove`. `OVERGROVE_HOME` wins over both. |
| DPAPI-encrypted sign-in tokens | The same file, readable only by its owner (mode 0600). No Linux service keeps secrets for programs like this one. |
| The recycle bin (`SHFileOperation`) | `gio trash` when the desktop has one; otherwise the folder is set aside whole under `trash/` in Overgrove's folder. Nothing is deleted for good. |
| DNS API for SRV records | A small DNS question of its own (UDP to the resolver in `/etc/resolv.conf`). |
| Job objects for the game and servers | A process group per program; a stuck server's whole group is ended, as the job did. |
| `CreateProcess` with no window | `process_group(0)`; Java prints to the pipes as it always did. |
| Window detection (`EnumWindows`) for the "Playing" phase | The game's own output decides the words on the bar; no window is asked. |
| `javaw.exe` | `bin/java`, found in `JAVA_HOME`, `PATH`, `/usr/lib/jvm`, `/usr/java`, `/opt`, `~/.jdks` and `~/.sdkman`. |
| Mojang's `windows-x64` runtimes | `linux-x64` (or `linux-arm64`, `linux-i386`). |
| Adoptium JDK as a zip | The same JDK as a tar archive, unpacked by Overgrove itself, permissions kept so `bin/java` still runs. |
| `;` in a classpath | `:`. |
| `win_args.txt` | `unix_args.txt`, which Forge and NeoForge write for Linux. |
| Named pipe to Discord | `discord-ipc-0..9` in `$XDG_RUNTIME_DIR`, the same protocol. |
| Registry scan for Microsoft Store's Bedrock | None; there is no store. |

Checksums never changed meaning: SHA-1 for Mojang's files, SHA-256 for Adoptium and
Horizon, SHA-512 for Modrinth packs — the same checks on both platforms.

## Building

```sh
cargo build --release          # the whole workspace; the interface waits on Linux
cargo test --manifest-path core/Cargo.toml
cargo build --release --target x86_64-pc-windows-msvc   # the Windows build, as ever
```

The `.cargo/config.toml` no longer pins a target: the workflows pass theirs, and a
player's machine builds for itself. libssl (OpenSSL) and pkg-config are wanted at build
time for the downloads, as on most Linux systems.

## The AppImage

`scripts/make-appimage.sh` packs a Linux build into one file with linuxdeploy. The Linux
workflow runs it as soon as the repository variable `LINUX_GUI` is set to 1 — the switch
is off until the interface exists, so no launcher without a window is ever handed out.
