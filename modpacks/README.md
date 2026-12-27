# Palm's modpack server

Where the Modpacks page in Palm publishes to and reads from: a Cloudflare Worker (`worker.js`) with a D1 database
(`schema.sql`). Both fit Cloudflare's free plan, which needs no payment card.

- A modpack is a list of mods with their versions and a description. No mod files are stored: Palm on each user's PC gets every
  mod from its own source, checks it, and looks for programs in it by itself.
- Anyone can read. To publish, Palm makes a random key on the user's PC and keeps it in the Windows Credential Manager.
  The server stores only the key's SHA-256. Whoever has the key owns the modpacks, and nobody else can change them.
  Nobody can restore a lost key, so Palm lets the user copy it (Modpacks, Published by you, Creator key).
- Every change is a new version of the same modpack. The server works out what changed and keeps all versions.
- Modpacks and mods can be starred: one star per key, and the same key as for publishing, stored as another hash, so the
  table does not say which creator starred what. Nobody can star their own modpack.
- The number beside Palm's name: every open Palm keeps one connection to a Durable Object, which counts them. It ends when Palm
  closes or crashes, and after 2.5 minutes of silence when a PC sleeps or goes offline. At most 10 count from one address. The address is
  kept with the connection and gone with it; nothing else about the user is sent.
- Limits: 10 changes, 30 stars and 20 connections a minute from one address, 200 new modpacks a day in all, 30 modpacks per creator, 100 mods per modpack.
- The Worker does not store who asked for what. The rate limit uses the address and does not keep it.

## Set it up once

This is done for Palm: the server runs at `https://palm-modpacks.palm-mods.workers.dev`. The steps are for a fork, or a new account.

You need a free Cloudflare account, the same one as for the report inbox. In this folder (`modpacks`):

1. `npx wrangler login` opens the browser and asks you to allow it.
2. `npx wrangler d1 create palm-modpacks` prints a `database_id`. Put it into `wrangler.toml`.
3. `npx wrangler d1 execute palm-modpacks --remote --file schema.sql` makes the tables.
4. `npx wrangler deploy` puts the Worker online and prints its address.
5. `node ../scripts/reports.mjs key | npx wrangler secret put DEV_KEY` gives the Worker the developer key of the report
   inbox, so that you can remove a modpack. Without it, only its creator can.
6. If the address is not `https://palm-modpacks.palm-mods.workers.dev`, put it into `SERVER` in `src-tauri/src/modpacks.rs`.

To check it: `<address>/v1/packs` answers `{"packs":[],"more":false,"total":0}`.

`node modpacks/open.mjs` tries the count of open Palms against `npx wrangler dev`.

After a change to `worker.js` only step 4 is needed; after one to `schema.sql`, step 3 first.

## Remove a modpack

"Report this modpack" in Palm sends a normal report with the modpack's id. With the developer key in `$key`:

```powershell
Invoke-RestMethod -Method Delete -Headers @{ Authorization = "Bearer $key" } "https://palm-modpacks.palm-mods.workers.dev/v1/packs/M-XXXXXXXX"
```

With `?block=1` at the end, its creator can no longer publish and all their modpacks disappear from the list.

## Try it on this PC

`npm run test:modpacks` runs the tests. For the whole way from Palm:

1. `node modpacks/local.mjs 8788 modpacks.db` (without a file name, everything is gone when it stops)
2. Start a debug build of Palm with `PALM_MODPACKS_URL=http://127.0.0.1:8788`. Release builds ignore this.

With the same variable set, `cargo test a_pack_travels -- --ignored` in `src-tauri` sends a modpack there and back.
