// The modpack server on this PC, for trying Palm against it: `node modpacks/local.mjs [port] [database file]`.
import { d1, serve } from "../reports/local.mjs";
import worker from "./worker.js";

const server = await serve({ DB: d1(process.argv[3], new URL("schema.sql", import.meta.url)), DEV_KEY: process.env.PALM_MODPACKS_KEY }, Number(process.argv[2]) || 8788, worker);
console.log(`Modpacks at http://127.0.0.1:${server.address().port}`);
