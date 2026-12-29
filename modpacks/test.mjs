// The modpack server from start to end. Run with `npm run test:modpacks`.
import assert from "node:assert/strict";
import { d1, serve } from "../reports/local.mjs";
import worker, { Open } from "./worker.js";

const [ANN, BOB, DEV] = ["a".repeat(64), "b".repeat(64), "d".repeat(64)];
const env = { DB: d1(":memory:", new URL("schema.sql", import.meta.url)), DEV_KEY: DEV, COUNTS_FOR: -1 };
const server = await serve(env, 0, worker);
const call = async (path, method = "GET", body, key) => {
  const r = await fetch(`http://127.0.0.1:${server.address().port}/v1/${path}`, { method, headers: key ? { Authorization: `Bearer ${key}` } : {}, body: body && JSON.stringify(body) });
  return [r.status, await r.json()];
};
const m = (n, more) => ({ uid: `github:a/mod${n}`, name: `Mod ${n}`, version: "1.0", programs: [], ...more });
const pack = (more) => ({ name: "Vice Nights", about: "Neon lights and better traffic.", runner: { kind: "specific", name: "LMB" }, intensity: "moderate", mods: [m(1), m(2)], ...more });
const post = (p, key = ANN, creator = "Ann_1") => call("packs", "POST", { creator, pack: p }, key);

try {
  // What is not a proper pack is refused, and claims no creator name.
  const runner = (r) => pack({ runner: r });
  for (const bad of [
    pack({ name: "ab" }), pack({ about: "short" }), pack({ intensity: "x" }), pack({ mods: [] }), pack({ mods: [m(1), m(1)] }), pack({ mods: [m(1, { uid: "file:mine" })] }),
    pack({ mods: [m(1, { uid: "nothing" })] }), pack({ mods: Array.from({ length: 101 }, (_, i) => m(i)) }), pack({ mods: [m(1, { programs: [{ file: "a.exe", why: "" }] })] }),
    runner(undefined), runner({ kind: "specific" }), runner({ kind: "specific", name: "Other" }), runner({ kind: "custom", name: "Mine" }), runner({ kind: "custom", link: "http://x.org" }),
    runner({ kind: "custom", link: "https://user:pw@x.org" }), runner({ kind: "custom", link: "javascript:alert(1)" }),
  ])
    assert.equal((await post(bad))[0], 400, JSON.stringify(bad));
  for (const name of ["", "ab", "a b c", "-ann-", "Аnn", "x".repeat(25)]) assert.equal((await post(pack(), ANN, name))[0], 400, name);
  assert.equal((await post(pack(), ANN, "Palm-Official"))[0], 409);
  assert.equal((await post(pack(), "short"))[0], 401);
  assert.deepEqual((await call("mine", "GET", undefined, ANN))[1], { name: "", packs: [] });

  // Published, and there for everyone.
  const [made, first] = await post(pack({ name: "Vice\u202e Nights" }));
  assert.equal(made, 201);
  assert.deepEqual([first.name, first.creator, first.version, first.count, first.runner], ["Vice Nights", "Ann_1", 1, 2, { kind: "specific", name: "LMB", link: "" }]);
  const { id } = first;
  assert.deepEqual((await call(`packs/${id}`))[1], first);
  assert.equal((await post(pack({ name: "VICE nights" })))[0], 409, "the same name twice");

  // A name belongs to one key, also when written a little differently.
  assert.equal((await post(pack(), BOB, "ann.1"))[0], 409);
  const [, other] = await post(pack({ name: "Any runner", runner: { kind: "universal", name: "LMB", link: "https://x.org" }, intensity: "light" }), BOB, "Bob");
  assert.deepEqual(other.runner, { kind: "universal", name: "", link: "" });
  const [, own] = await post(pack({ name: "Own runner", runner: { kind: "custom", name: "Mine", link: "https://x.org/r" } }), BOB, "ignored");
  assert.deepEqual([own.creator, own.runner], ["Bob", { kind: "custom", name: "Mine", link: "https://x.org/r" }]);

  // Only the creator changes a pack.
  const next = { base: 1, note: "Two new ones", pack: pack({ about: "Neon lights, better traffic, more.", mods: [m(2, { version: "2.0" }), m(3), m(4, { programs: [{ file: "tool/a.exe", why: "Converts sounds" }] })] }) };
  for (const key of [BOB, "c".repeat(64), DEV]) assert.equal((await call(`packs/${id}`, "PUT", next, key))[0], 403);
  assert.equal((await call(`packs/${id}`, "PUT", next))[0], 401);
  assert.equal((await call(`packs/${id}`, "DELETE", undefined, BOB))[0], 403);
  const [done, second] = await call(`packs/${id}`, "PUT", next, ANN);
  assert.equal(done, 200);
  assert.deepEqual([second.id, second.version, second.count, second.programs, second.created], [id, 2, 3, 1, first.created]);
  assert.deepEqual(second.history[0].changes, { added: ["Mod 3", "Mod 4"], removed: ["Mod 1"], changed: [{ name: "Mod 2", from: "1.0", to: "2.0" }], info: ["about"] });
  assert.deepEqual(second.history.map((v) => [v.version, v.note]), [[2, "Two new ones"], [1, ""]]);

  // Everyone sees the new version, in the list and on its page.
  const [, all] = await call("packs");
  assert.deepEqual([all.total, all.more, all.packs[0].id, all.packs[0].version], [3, false, id, 2]);
  assert.equal((await call(`packs/${id}`))[1].mods.length, 3);

  // An update made from an old version is not written over a newer one, not even at the same moment.
  assert.equal((await call(`packs/${id}`, "PUT", next, ANN))[0], 409);
  assert.equal((await call(`packs/${id}`, "PUT", { ...next, base: 2 }, ANN))[0], 400, "nothing changed");
  const race = await Promise.all([5, 6].map((n) => call(`packs/${id}`, "PUT", { base: 2, pack: pack({ mods: [m(n)] }) }, ANN)));
  assert.deepEqual(race.map((r) => r[0]).sort(), [200, 409]);
  assert.equal((await call(`packs/${id}`))[1].version, 3);

  // The order is the creator's, and moving a mod is a change of its own.
  const lined = async (base, ns) => (await call(`packs/${id}`, "PUT", { base, pack: pack({ mods: ns.map((n) => m(n)) }) }, ANN))[1];
  await lined(3, [1, 2, 3]);
  const moved = await lined(4, [3, 1, 2]);
  assert.deepEqual([moved.mods.map((x) => x.name), moved.history[0].changes.info], [["Mod 3", "Mod 1", "Mod 2"], ["order"]]);
  assert.deepEqual((await lined(5, [3, 4, 2])).history[0].changes.info, [], "added and removed ones do not move the rest");

  // Finding: a runner's list has the universal ones, and never one for another runner.
  const names = async (q) => (await call(`packs?${q}`))[1].packs.map((p) => p.name).sort();
  assert.deepEqual(await names("runner=LMB"), ["Any runner", "Vice Nights"]);
  assert.deepEqual(await names("runner=Vodka+Continued"), ["Any runner"], "a runner of its own, not everyone's packs");
  assert.deepEqual(await names("runner=Tequila"), ["Any runner"]);
  assert.deepEqual(await names("runner=Shadder"), ["Any runner"]);
  assert.deepEqual(await names("runner=custom"), ["Own runner"]);
  assert.deepEqual(await names("intensity=light"), ["Any runner"]);
  assert.deepEqual(await names("q=NEON%20bob"), ["Any runner", "Own runner"]);
  assert.deepEqual(await names("q=%25"), []);
  assert.deepEqual((await call("mine", "GET", undefined, BOB))[1].packs.length, 2);

  // One star per key, never for one's own pack, and gone with the pack.
  const star = (target, key, method = "PUT") => call(`stars/${encodeURIComponent(target)}`, method, undefined, key);
  const CAT = "c".repeat(64);
  assert.equal(second.stars, 0);
  assert.deepEqual(await star(id, BOB), [200, { stars: 1 }]);
  assert.deepEqual(await star(id, BOB), [200, { stars: 1 }], "twice is once");
  assert.deepEqual(await star(id, CAT), [200, { stars: 2 }], "no creator name is needed");
  assert.equal((await star(id, ANN))[0], 403);
  assert.equal((await star(id))[0], 401);
  assert.equal((await star("M-ZZZZZZZZ", BOB))[0], 404);
  for (const bad of ["file:mine", "link:x", "nothing", "github:a b"]) assert.equal((await star(bad, BOB))[0], 400, bad);
  assert.equal((await call("stars/%zz", "PUT", undefined, BOB))[0], 400);
  assert.equal((await call(`packs/${id}`))[1].stars, 2);
  assert.deepEqual((await call("packs?sort=stars"))[1].packs.map((p) => p.stars), [2, 0, 0]);
  await star("github:a/Mod.1", BOB);
  await star("github:a/Mod.1", ANN);
  await star("github:a/mod2", ANN);
  assert.deepEqual(await star("github:a/mod2", ANN, "DELETE"), [200, { stars: 0 }]);
  assert.deepEqual((await call("stars"))[1], { stars: { "github:a/Mod.1": 2 } }, "mods only");
  await star(other.id, ANN);

  // Open Palms. The connections themselves need Cloudflare's runtime: modpacks/open.mjs tries them.
  assert.equal((await call("open"))[0], 403, "not from Palm's window");
  const sockets = [];
  const room = new Open({ getWebSockets: (tag) => sockets.filter((w) => !tag || w.tag === tag) });
  const palm = (tag, ago = 60_000) => {
    const w = { tag, at: Date.now() - ago, readyState: 1, said: [], send: (x) => w.said.push(x), close: () => (w.readyState = 2), serializeAttachment: (x) => (w.at = x), deserializeAttachment: () => w.at };
    sockets.push(w);
    return w;
  };
  const [one, two, asleep] = [palm("a"), palm("b"), palm("c", 151_000)];
  room.webSocketMessage(one);
  assert.deepEqual([one.said, asleep.readyState], [["2"], 2], "a silent one is not counted and gets closed");
  room.webSocketClose(two);
  one.at -= 60_000;
  room.webSocketMessage(one);
  assert.equal(one.said[1], "1", "gone at once");
  room.webSocketMessage(one);
  assert.equal(one.readyState, 2, "asks too often");
  for (let i = 0; i < 10; i++) palm("d");
  assert.equal((await room.fetch(new Request("https://x/", { headers: { "CF-Connecting-IP": "d" } }))).status, 429, "one address cannot fake a crowd");

  // Taken down by its creator, or by the developer together with the creator.
  assert.equal((await call(`packs/${other.id}`, "DELETE", undefined, BOB))[0], 200);
  assert.equal((await call(`packs/${other.id}`))[0], 404);
  assert.equal((await env.DB.prepare("SELECT COUNT(*) AS n FROM stars WHERE target = ?").bind(other.id).first()).n, 0);
  assert.equal((await call(`packs/${own.id}?block=1`, "DELETE", undefined, DEV))[0], 200);
  assert.equal((await post(pack({ name: "Again" }), BOB))[0], 403);
  assert.equal((await call("packs/M-nothing"))[0], 404);
  console.log("modpacks: all fine");
} finally {
  server.close();
}
