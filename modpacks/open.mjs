// The count of open Palms in Cloudflare's own runtime. First `npx wrangler dev --port 8789` in this folder, then `node modpacks/open.mjs [port]`.
import assert from "node:assert/strict";
import { get } from "node:http";

const port = Number(process.argv[2]) || 8789;
const nap = (ms) => new Promise((ok) => setTimeout(ok, ms));
/** A Palm: the numbers it was told, `ask`, `close` (says goodbye) and `kill` (does not). Or the status it was refused with. */
const palm = (from, origin = "http://tauri.localhost") =>
  new Promise((ok, no) => {
    const headers = { Connection: "Upgrade", Upgrade: "websocket", "Sec-WebSocket-Version": 13, "Sec-WebSocket-Key": "MDEyMzQ1Njc4OWFiY2RlZg==", Origin: origin, "CF-Connecting-IP": from };
    const r = get({ port, host: "127.0.0.1", path: "/v1/open", headers });
    r.on("error", no).on("response", (x) => ok(x.resume().statusCode));
    r.on("upgrade", (_, socket, head) => {
      const told = [];
      const read = (b) => {
        for (let i = 0; i + 1 < b.length; i += 2 + b[i + 1]) if (b[i] === 0x81) told.push(Number(b.subarray(i + 2, i + 2 + b[i + 1])));
      };
      read(head);
      socket.on("data", read).on("error", () => {});
      // Frames from a client are masked; this mask changes nothing.
      ok({ told, ask: () => socket.write(Buffer.from([0x81, 0x80, 0, 0, 0, 0])), close: () => socket.write(Buffer.from([0x88, 0x82, 0, 0, 0, 0, 3, 232])), kill: () => socket.destroy() });
    });
  });
/** What a new Palm is told, itself left out. */
const others = async () => {
  const p = await palm("10.0.0.99");
  await nap(300);
  p.close();
  await nap(300);
  return p.told[0] - 1;
};

assert.equal(await palm("10.0.0.1", "https://example.org"), 403, "a web page");
assert.equal(await others(), 0);
const [a, b, c] = [await palm("10.0.0.1"), await palm("10.0.0.2"), await palm("10.0.0.3")];
assert.equal(await others(), 3);
a.close();
await nap(300);
assert.equal(await others(), 2, "closed: gone at once");
b.kill();
await nap(500);
assert.equal(await others(), 1, "crashed: gone at once");
const again = await palm("10.0.0.2");
assert.equal(await others(), 2, "restarted: counted once");
await nap(5_500);
c.ask();
await nap(300);
assert.deepEqual(c.told, [3, 2], "asked again");
const crowd = [];
for (let i = 0; i < 12; i++) crowd.push(await palm("10.0.0.7"));
assert.deepEqual(crowd.slice(10), [429, 429], "one address counts 10 times at most");
for (const p of [again, c, ...crowd.slice(0, 10)]) p.close();
await nap(500);
assert.equal(await others(), 0);
console.log("open: all fine");
process.exit(0);
