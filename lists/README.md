# Public server list and island gallery

Overgrove reads `servers.json` and `islands.json` from this folder when someone opens the page. Only the owner of the repository changes them.

## Proposing
Open an issue with the **Add a server** or **Share an island** form. The owner reads it and, if it fits, changes the file.

## Rules
- No adult or gambling servers, and no servers that exist only for cracked (unpaid) copies of Minecraft.
- You run the server, or you have its owner's permission to list it.
- No Minecraft textures, models, sounds or other game files inside anything you send.
- You made the island, or may share it, and you agree that anyone may download and use it in Overgrove.
- A listing can be removed at any time. Ask in an issue to have yours removed.

## Server rules
`rules.json` names servers and the Overgrove client features they don't allow. Overgrove puts it into an instance before a start with the client.

## For the owner
An island is two files in `islands/`: the island (`.json`, at most 2 MB) and its preview (`.png`, at most 512 KB). Give them short names of letters, digits, `-` and `_`.

Run `python lists/check.py` before saving a change. For a new island it prints the `size` and `sha256` to write.

```json
{ "name": "", "address": "play.example.com", "description": "", "versions": "26.4", "language": "English", "tags": ["survival"], "website": "https://example.com" }
```
```json
{ "name": "", "maker": "", "file": "my-island.json", "size": 0, "sha256": "", "preview": "my-island.png" }
```

## Mod packs
`packs.json` lists the mod packs of the Client tab: each mod by its Modrinth slug and project id. It is built into the exe; the mods themselves are downloaded from Modrinth.
