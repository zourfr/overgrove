# Friends service

Keeps who is friends with whom, who is online, which Minecraft version they play, and invites for 30 minutes. No chat, no Microsoft names or ids, no network addresses. It runs on Cloudflare Workers with a D1 database.

Check it on your PC (Node 24): `node service/local.mjs`. Serve it there: `node service/local.mjs 8799`, and build Overgrove with `OVERGROVE_FRIENDS=http://127.0.0.1:8799/`.

## Put it online

In this folder, with a free Cloudflare account:

1. `npx wrangler login`
2. `npx wrangler d1 create overgrove-friends`, then put the id it prints into `wrangler.jsonc`
3. `npx wrangler d1 execute overgrove-friends --remote --file schema.sql`
4. `npx wrangler deploy`
5. On GitHub: Settings, Secrets and variables, Actions, Secrets: add `OVERGROVE_FRIENDS` with the address it prints, ending in `/`

The free plan has 100,000 requests and 100,000 database writes a day. Each player who is online asks every 90 seconds (`NEXT` in `worker.mjs`), so that is about 2,500 hours of players a day. Beyond it, friends lists stop until midnight UTC; nothing else in Overgrove depends on them.
