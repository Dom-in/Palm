// Palm's community modpacks, a Cloudflare Worker with a D1 database. Anyone may read. Publishing needs a
// creator's key, which Palm makes on the user's PC: the first pack published with it claims the creator's name,
// and from then on only that key changes their packs. No mod files are stored, only which mods a pack has.
// Whatever is said here about a mod is its publisher's word. Palm checks every mod again on the user's PC.

const RUNNERS = ["Vodka", "Shadder", "LMB", "Suspect", "Vodka Continued", "Tequila"];
const KINDS = ["specific", "custom", "universal"];
const INTENSITIES = ["light", "moderate", "heavy", "very-heavy"];
const SORTS = { stars: "stars DESC, p.updated DESC", updated: "p.updated DESC", created: "p.created DESC", mods: "p.mods DESC, p.updated DESC", name: "p.low" };
/** The longest body. */
const MOST = 200_000;
const MODS = 100;
const PAGE = 30;
/** Packs of one creator, and new ones a day from everyone together, so a flood cannot fill the database. */
const EACH = 30;
const DAILY = 200;
/** Versions shown in a pack's history. */
const HISTORY = 50;
/** Names that would pass for Palm's own. */
const RESERVED = ["palm", "palmteam", "palmmodmanager", "palmofficial", "official", "admin", "administrator", "moderator"];

class Refused extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

const json = (value, status = 200) =>
  new Response(JSON.stringify(value), { status, headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" } });

/** The body, given up on as soon as it is too long, whatever its header says. */
async function body(request) {
  const parts = [];
  let size = 0;
  for await (const part of request.body ?? []) {
    size += part.length;
    if (size > MOST) throw new Refused(413, "The modpack is too large");
    parts.push(part);
  }
  try {
    const value = JSON.parse(await new Blob(parts).text());
    if (value && typeof value === "object" && !Array.isArray(value)) return value;
  } catch {
    // Said below.
  }
  throw new Refused(400, "Not a JSON object");
}

/** Text without control characters, and without the invisible ones that turn the direction or fake another name. */
const plain = (v, most) => (typeof v === "string" ? v : "").replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g, "").trim().slice(0, most);
const line = (v, most) => plain(v, most * 2).replace(/\s+/g, " ").slice(0, most);

const hash = async (t) => [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(t)))].map((b) => b.toString(16).padStart(2, "0")).join("");
const bearer = (request) => /^Bearer (.+)$/.exec(request.headers.get("Authorization") ?? "")?.[1] ?? "";

async function developer(request, env) {
  const [want, got] = [env.DEV_KEY ?? "", bearer(request)];
  // Through hashes, so the time taken says nothing about the key.
  return want.length >= 32 && !!got && (await hash(want)) === (await hash(got));
}

/** Whose key this is. Null: a new one. */
async function creator(request, env) {
  const key = bearer(request);
  if (!/^[0-9a-f]{64}$/.test(key)) throw new Refused(401, "The creator key is missing");
  const known = await env.DB.prepare("SELECT id, name, blocked FROM creators WHERE key = ?").bind(await hash(key)).first();
  if (known?.blocked) throw new Refused(403, "This creator can no longer publish");
  return known;
}

async function slowly(request, limit) {
  if (limit && !(await limit.limit({ key: request.headers.get("CF-Connecting-IP") ?? "" })).success) throw new Refused(429, "Too many changes. Try again in a minute.");
}

function link(v) {
  let u;
  try {
    u = new URL(line(v, 300));
  } catch {
    // Said below.
  }
  if (!u || u.protocol !== "https:" || u.username || u.password || !u.hostname.includes(".")) throw new Refused(400, "A custom runner needs a link that starts with https://");
  return u.href;
}

function mod(m) {
  const uid = typeof m?.uid === "string" ? m.uid : "";
  // "file:" is a file from someone's PC: nobody else could get it.
  if (!/^[a-z0-9]{2,20}:[!-~]{1,200}$/.test(uid) || uid.startsWith("file:")) throw new Refused(400, "A mod in this modpack has no source others can get it from");
  const name = line(m.name, 120);
  if (!name) throw new Refused(400, "A mod has no name");
  const programs = Array.isArray(m.programs) ? m.programs.slice(0, 20).map((p) => ({ file: line(p?.file, 260), why: line(p?.why, 300) })) : [];
  for (const p of programs) if (!p.file || !p.why) throw new Refused(400, `Say why ${name} comes with a program`);
  return { uid, name, version: line(m.version, 80) || null, programs };
}

/** A pack as it may be stored, or why not. */
function checked(p) {
  const pack = { name: line(p?.name, 60), about: plain(p?.about, 1500), kind: p?.runner?.kind, runner: "", link: "", intensity: p?.intensity };
  if (pack.name.length < 3) throw new Refused(400, "The name needs at least 3 characters");
  if (pack.about.length < 10) throw new Refused(400, "The description needs at least 10 characters");
  if (!KINDS.includes(pack.kind)) throw new Refused(400, "Choose the runner this modpack is for");
  if (pack.kind === "specific") {
    if (!RUNNERS.includes(p.runner.name)) throw new Refused(400, "Choose the runner this modpack is for");
    pack.runner = p.runner.name;
  }
  if (pack.kind === "custom") {
    pack.link = link(p.runner.link);
    pack.runner = line(p.runner.name, 60);
  }
  if (!INTENSITIES.includes(pack.intensity)) throw new Refused(400, "Choose how demanding this modpack is");
  if (!Array.isArray(p.mods) || !p.mods.length) throw new Refused(400, "Add at least one mod");
  if (p.mods.length > MODS) throw new Refused(400, `A modpack holds at most ${MODS} mods`);
  const mods = p.mods.map(mod);
  if (new Set(mods.map((m) => m.uid)).size < mods.length) throw new Refused(400, "A mod is in this modpack twice");
  return [{ ...pack, low: pack.name.toLowerCase(), mods: mods.length, programs: mods.filter((m) => m.programs.length).length, faces: JSON.stringify(mods.slice(0, 4).map((m) => m.uid)) }, mods];
}

/** What a new version changes, by name. */
function difference(was, old, now, mods) {
  const added = mods.filter((m) => !old.some((o) => o.uid === m.uid)).map((m) => m.name);
  const removed = old.filter((o) => !mods.some((m) => m.uid === o.uid)).map((o) => o.name);
  const changed = mods.flatMap((m) => {
    const o = old.find((x) => x.uid === m.uid);
    return o && o.version !== m.version ? [{ name: m.name, from: o.version, to: m.version }] : [];
  });
  const info = ["name", "about", "intensity"].filter((k) => was[k] !== now[k]);
  const both = (list, other) => list.filter((m) => other.some((o) => o.uid === m.uid)).map((m) => m.uid).join(" ");
  if (both(old, mods) !== both(mods, old)) info.push("order");
  if (was.kind !== now.kind || was.runner !== now.runner || was.link !== now.link) info.push("runner");
  return { added, removed, changed, info };
}

const FIELDS = "p.id, p.name, p.about, p.kind, p.runner, p.link, p.intensity, p.version, p.created, p.updated, p.mods, p.programs, p.faces, c.name AS creator, COALESCE((SELECT n FROM counts WHERE target = p.id), 0) AS stars";
const FROM = "FROM packs p JOIN creators c ON c.id = p.creator";
const shown = ({ kind, runner, link, mods, faces, ...p }) => ({ ...p, runner: { kind, name: runner, link }, count: mods, faces: JSON.parse(faces) });

async function list(url, env) {
  const q = url.searchParams;
  const [where, values] = [["c.blocked = 0"], []];
  if (RUNNERS.includes(q.get("runner"))) {
    where.push("(p.kind = 'universal' OR p.kind = 'specific' AND p.runner = ?)");
    values.push(q.get("runner"));
  } else if (["custom", "universal"].includes(q.get("runner"))) {
    where.push("p.kind = ?");
    values.push(q.get("runner"));
  }
  if (INTENSITIES.includes(q.get("intensity"))) {
    where.push("p.intensity = ?");
    values.push(q.get("intensity"));
  }
  for (const word of line(q.get("q"), 80).toLowerCase().split(" ").filter(Boolean)) {
    where.push("instr(p.low || ' ' || lower(p.about) || ' ' || lower(c.name), ?) > 0");
    values.push(word);
  }
  const from = Math.max(0, Math.floor(Number(q.get("page")) || 0)) * PAGE;
  const sql = `SELECT ${FIELDS} ${FROM} WHERE ${where.join(" AND ")} ORDER BY ${SORTS[q.get("sort")] ?? SORTS.updated}, p.id LIMIT ${PAGE + 1} OFFSET ${from}`;
  const { results } = await env.DB.prepare(sql).bind(...values).all();
  const { n } = await env.DB.prepare(`SELECT COUNT(*) AS n ${FROM} WHERE ${where.join(" AND ")}`).bind(...values).first();
  return json({ packs: results.slice(0, PAGE).map(shown), more: results.length > PAGE, total: n });
}

/** The newest version of a pack with its mods, and what every version changed. */
async function one(id, env, status = 200) {
  const pack = await env.DB.prepare(`SELECT ${FIELDS}, v.mods AS list ${FROM} JOIN versions v ON v.pack = p.id AND v.version = p.version WHERE p.id = ? AND c.blocked = 0`).bind(id).first();
  if (!pack) throw new Refused(404, "This modpack is no longer there");
  const { results } = await env.DB.prepare(`SELECT version, at, note, changes FROM versions WHERE pack = ? ORDER BY version DESC LIMIT ${HISTORY}`).bind(id).all();
  const { list: mods, ...p } = pack;
  return json({ ...shown(p), mods: JSON.parse(mods), history: results.map((v) => ({ ...v, changes: JSON.parse(v.changes) })) }, status);
}

async function mine(request, env) {
  const own = await creator(request, env);
  if (!own) return json({ name: "", packs: [] });
  const { results } = await env.DB.prepare(`SELECT ${FIELDS} ${FROM} WHERE p.creator = ? ORDER BY p.updated DESC`).bind(own.id).all();
  return json({ name: own.name, packs: results.map(shown) });
}

/** A new creator, once their first pack is known to be good. */
async function join(request, name, env) {
  const text = line(name, 40);
  if (!/^[A-Za-z0-9](?:[A-Za-z0-9_.-]{1,22})[A-Za-z0-9]$/.test(text)) throw new Refused(400, "A creator name has 3 to 24 letters, digits, dots, dashes or underscores");
  const low = text.toLowerCase().replace(/[_.-]/g, "");
  if (RESERVED.includes(low)) throw new Refused(409, "This creator name is taken");
  const taken = await env.DB.prepare("INSERT INTO creators (key, name, low, at) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING").bind(await hash(bearer(request)), text, low, new Date().toISOString()).run();
  const own = await creator(request, env);
  if (!taken.meta.changes && !own) throw new Refused(409, "This creator name is taken");
  return own;
}

async function publish(request, env) {
  let own = await creator(request, env);
  await slowly(request, env.LIMIT);
  const b = await body(request);
  const [pack, mods] = checked(b.pack);
  const day = new Date(Date.now() - 86_400_000).toISOString();
  if ((await env.DB.prepare("SELECT COUNT(*) AS n FROM packs WHERE created >= ?").bind(day).first()).n >= DAILY) throw new Refused(429, "Too many new modpacks today. Try again tomorrow.");
  own ??= await join(request, b.creator, env);
  if ((await env.DB.prepare("SELECT COUNT(*) AS n FROM packs WHERE creator = ?").bind(own.id).first()).n >= EACH) throw new Refused(409, `A creator can have at most ${EACH} modpacks`);
  // Letters and digits that are not mixed up when read out.
  const id = "M-" + [...crypto.getRandomValues(new Uint8Array(8))].map((x) => "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"[x % 32]).join("");
  const at = new Date().toISOString();
  const row = { id, creator: own.id, ...pack, version: 1, created: at, updated: at };
  const names = Object.keys(row);
  const twin = () => env.DB.prepare("SELECT id FROM packs WHERE creator = ? AND low = ?").bind(own.id, pack.low).first();
  if (await twin()) throw new Refused(409, "You already have a modpack with this name");
  await env.DB.batch([
    env.DB.prepare(`INSERT INTO packs (${names.join(", ")}) VALUES (${names.map(() => "?").join(", ")})`).bind(...Object.values(row)),
    env.DB.prepare("INSERT INTO versions (pack, version, at, note, changes, mods) VALUES (?, 1, ?, '', ?, ?)").bind(id, at, JSON.stringify({ added: mods.map((m) => m.name), removed: [], changed: [], info: [] }), JSON.stringify(mods)),
  ]);
  return one(id, env, 201);
}

/** The pack, when this key may change it. */
async function owned(id, request, env) {
  const own = await creator(request, env);
  const was = await env.DB.prepare("SELECT * FROM packs WHERE id = ?").bind(id).first();
  if (!was) throw new Refused(404, "This modpack is no longer there");
  if (!own || was.creator !== own.id) throw new Refused(403, "Only its creator can change this modpack");
  return was;
}

async function update(id, request, env) {
  const was = await owned(id, request, env);
  await slowly(request, env.LIMIT);
  const b = await body(request);
  const [pack, mods] = checked(b.pack);
  const late = () => new Refused(409, "This modpack was changed from another place in the meantime. Open it again, then make your changes.");
  if (b.base !== was.version) throw late();
  const twin = await env.DB.prepare("SELECT id FROM packs WHERE creator = ? AND low = ? AND id <> ?").bind(was.creator, pack.low, id).first();
  if (twin) throw new Refused(409, "You already have a modpack with this name");
  const old = await env.DB.prepare("SELECT mods FROM versions WHERE pack = ? AND version = ?").bind(id, was.version).first();
  const changes = difference(was, JSON.parse(old.mods), pack, mods);
  if (!Object.values(changes).some((x) => x.length) && old.mods === JSON.stringify(mods)) throw new Refused(400, "Nothing has changed");
  const [at, version] = [new Date().toISOString(), was.version + 1];
  const names = Object.keys(pack);
  try {
    // Two updates at once cannot both make this version: the second fails as a whole.
    await env.DB.batch([
      env.DB.prepare("INSERT INTO versions (pack, version, at, note, changes, mods) VALUES (?, ?, ?, ?, ?, ?)").bind(id, version, at, plain(b.note, 500), JSON.stringify(changes), JSON.stringify(mods)),
      env.DB.prepare(`UPDATE packs SET ${names.map((n) => `${n} = ?`).join(", ")}, version = ?, updated = ? WHERE id = ?`).bind(...Object.values(pack), version, at, id),
    ]);
  } catch (e) {
    const now = await env.DB.prepare("SELECT version FROM packs WHERE id = ?").bind(id).first();
    if (now?.version === was.version) throw e;
    throw late();
  }
  return one(id, env);
}

/** By its creator, or by the developer, who can block the creator as well. */
async function remove(id, url, request, env) {
  const dev = await developer(request, env);
  const was = dev ? await env.DB.prepare("SELECT creator FROM packs WHERE id = ?").bind(id).first() : await owned(id, request, env);
  if (!was) throw new Refused(404, "This modpack is no longer there");
  const steps = [env.DB.prepare("DELETE FROM packs WHERE id = ?").bind(id), env.DB.prepare("DELETE FROM versions WHERE pack = ?").bind(id), env.DB.prepare("DELETE FROM stars WHERE target = ?").bind(id), env.DB.prepare("DELETE FROM counts WHERE target = ?").bind(id)];
  if (dev && url.searchParams.get("block") === "1") steps.push(env.DB.prepare("UPDATE creators SET blocked = 1 WHERE id = ?").bind(was.creator));
  await env.DB.batch(steps);
  return json({ deleted: id });
}

/** Counts of all mods with a star. Every Palm asks for them, so one answer serves for some minutes. */
let counted = { at: 0, stars: {} };

async function starred(env) {
  if (Date.now() - counted.at > (env.COUNTS_FOR ?? 300_000)) {
    // shortcut: the 5000 most starred mods, page it when more than that have a star.
    const { results } = await env.DB.prepare("SELECT target, n FROM counts WHERE n > 0 AND target NOT LIKE 'M-%' ORDER BY n DESC LIMIT 5000").all();
    counted = { at: Date.now(), stars: Object.fromEntries(results.map((r) => [r.target, r.n])) };
  }
  return json({ stars: counted.stars });
}

/** One star per key for a modpack or a mod. A star given or taken back twice changes nothing. */
async function star(target, on, request, env) {
  const own = await creator(request, env);
  await slowly(request, env.STARS);
  if (/^M-[0-9A-Z]{8}$/.test(target)) {
    const pack = await env.DB.prepare("SELECT p.creator FROM packs p JOIN creators c ON c.id = p.creator WHERE p.id = ? AND c.blocked = 0").bind(target).first();
    if (!pack) throw new Refused(404, "This modpack is no longer there");
    if (on && own?.id === pack.creator) throw new Refused(403, "You cannot star your own modpack");
  } else if (!/^[a-z0-9]{2,20}:[!-~]{1,200}$/.test(target) || /^(file|link):/.test(target)) throw new Refused(400, "Only a listed mod or a modpack can get a star");
  // Hashed apart from the creator's key, so the table does not say which creator starred what.
  const who = await hash(`star ${bearer(request)}`);
  await env.DB.batch([
    on ? env.DB.prepare("INSERT INTO stars (target, who) VALUES (?, ?) ON CONFLICT DO NOTHING").bind(target, who) : env.DB.prepare("DELETE FROM stars WHERE target = ? AND who = ?").bind(target, who),
    env.DB.prepare("INSERT INTO counts (target, n) SELECT ?1, COUNT(*) FROM stars WHERE target = ?1 ON CONFLICT (target) DO UPDATE SET n = excluded.n").bind(target),
  ]);
  return json(await env.DB.prepare("SELECT n AS stars FROM counts WHERE target = ?").bind(target).first());
}

/** Palm asks for the number every minute. Without a question for this long, its PC sleeps or lost its connection. */
const SILENT = 150_000;
/** Connections from one address that count: enough for a household, few enough that nobody fakes a crowd from one PC. */
const TOGETHER = 10;

/** The open Palms: one connection each, which ends by itself when Palm closes or crashes. */
export class Open {
  constructor(state) {
    this.state = state;
    this.last = { at: 0, n: 0 };
  }

  /** Those still there. Connections that went silent are closed. */
  live(tag) {
    return this.state.getWebSockets(tag).filter((ws) => {
      if (ws.readyState !== 1) return false;
      if (Date.now() - ws.deserializeAttachment() <= SILENT) return true;
      ws.close(1001);
      return false;
    });
  }

  /** Counted again after some seconds at the earliest, so that many Palms asking at once cost little. */
  count() {
    if (Date.now() - this.last.at > 5_000) this.last = { at: Date.now(), n: this.live().length };
    return String(this.last.n);
  }

  async fetch(request) {
    const from = request.headers.get("CF-Connecting-IP") ?? "";
    // One IPv6 connection has a whole /64 of addresses.
    const tag = from.includes(":") ? from.split(":").slice(0, 4).join(":") : from || "local";
    if (this.live(tag).length >= TOGETHER) return json({ error: "Too many connections" }, 429);
    const [theirs, ours] = Object.values(new WebSocketPair());
    this.state.acceptWebSocket(ours, [tag]);
    ours.serializeAttachment(Date.now());
    this.last.at = 0;
    ours.send(this.count());
    return new Response(null, { status: 101, webSocket: theirs });
  }

  webSocketMessage(ws) {
    // Nobody needs the number this often: it would only use up the free plan.
    if (Date.now() - ws.deserializeAttachment() < 5_000) return ws.close(1008);
    ws.serializeAttachment(Date.now());
    ws.send(this.count());
  }

  webSocketClose(ws) {
    this.last.at = 0;
    ws.close();
  }
}

/** Only for Palm's own window: a web page must not count its visitors as open Palms. */
async function enter(request, env) {
  if (request.headers.get("Upgrade") !== "websocket" || request.headers.get("Origin") !== "http://tauri.localhost") throw new Refused(403, "Only for Palm");
  await slowly(request, env.JOINS);
  return env.OPEN.get(env.OPEN.idFromName("all")).fetch(request);
}

function named(path) {
  try {
    return decodeURIComponent(path.slice("/v1/stars/".length));
  } catch {
    throw new Refused(400, "Only a listed mod or a modpack can get a star");
  }
}

async function answer(request, env) {
  const url = new URL(request.url);
  const [method, path] = [request.method, url.pathname];
  if (path === "/v1/packs" && method === "GET") return list(url, env);
  if (path === "/v1/packs" && method === "POST") return publish(request, env);
  if (path === "/v1/mine" && method === "GET") return mine(request, env);
  if (path === "/v1/stars" && method === "GET") return starred(env);
  if (path === "/v1/open" && method === "GET") return enter(request, env);
  if (path.startsWith("/v1/stars/") && (method === "PUT" || method === "DELETE")) return star(named(path), method === "PUT", request, env);
  const id = /^\/v1\/packs\/(M-[0-9A-Z]{8})$/.exec(path)?.[1];
  if (id && method === "GET") return one(id, env);
  if (id && method === "PUT") return update(id, request, env);
  if (id && method === "DELETE") return remove(id, url, request, env);
  throw new Refused(404, "Nothing here");
}

export default {
  async fetch(request, env) {
    try {
      return await answer(request, env);
    } catch (e) {
      if (e instanceof Refused) return json({ error: e.message }, e.status);
      console.error(e);
      return json({ error: "The modpack server had a problem" }, 500);
    }
  },
};
