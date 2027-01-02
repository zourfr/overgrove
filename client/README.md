# Overgrove client

A Fabric mod for Minecraft 26.4.1. Right Shift opens its menu: screen pieces with a HUD editor, themes, profiles per server, waypoints, zoom (hold C), streamer mode (F8) and a key conflict list.
No other mods are needed and it does not use the network. `python build.py` writes `overgrove-client.jar` from the installed game.
The launcher has the jar built in, so rebuild both after a change.

- `features.json` is the one list of features; `"ready": false` hides what is not built yet.
- `rules.json` says what servers do not allow. A `config/overgrove-rules.json` in the instance replaces it.
- Settings are in `config/overgrove-client.json`; the format is written at the top of `Config.java`.
- The self-check of the pure logic is `test/Check.java`; how to run it is written there.
