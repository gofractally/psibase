// THE PROOF'S SERVER. It stands in for two things of the design and says
// which in each line of its log: THE HOST (the read door for blocks, by
// content id, whole or by Range; and the signer of swarm passes), and the
// PsiTube site (the test page and its scripts). No chain, no session, no
// billing: it counts bytes and writes down who asked.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";
import { fileURLToPath } from "node:url";
import { cidFromText } from "./lib/cid.mjs";
import { BLOCK_PREFIX } from "./lib/verify.mjs";
import { PASS_LIFE_MS, signPass } from "./lib/pass.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const CID_TS = path.join(here, "../../CommonApi/common/packages/common-lib/src/cid.ts");
const modules = path.join(here, "node_modules");
const FILES = {
    "/": ["text/html", path.join(here, "page/player.html")],
    "/player.mjs": ["text/javascript", path.join(here, "page/player.mjs")],
    "/block-loader.mjs": ["text/javascript", path.join(here, "page/block-loader.mjs")],
    "/lib/verify.mjs": ["text/javascript", path.join(here, "lib/verify.mjs")],
    "/lib/manifest.mjs": ["text/javascript", path.join(here, "lib/manifest.mjs")],
    "/lib/p2p-config.mjs": ["text/javascript", path.join(here, "lib/p2p-config.mjs")],
    "/dist/manifest.wasm": ["application/wasm", path.join(here, "dist/manifest.wasm")],
    "/vendor/hls.mjs": ["text/javascript", path.join(modules, "hls.js/dist/hls.mjs")],
    "/vendor/p2p-hlsjs.mjs": ["text/javascript", path.join(modules, "p2p-media-loader-hlsjs/dist/p2p-media-loader-hlsjs.es.js")],
    "/vendor/p2p-core.mjs": ["text/javascript", path.join(modules, "p2p-media-loader-core/dist/p2p-media-loader-core-hls.es.js")],
};

/** Who asked: the test gives each page its own name in its User-Agent. */
const whoOf = (request) => /psitube-proof\/([a-z0-9-]+)/.exec(request.headers["user-agent"] ?? "")?.[1] ?? "?";

/**
 * `blocks`: the directory of blocks by content id. `hostKey`: the private
 * key passes are signed with. `corrupt`: `{ who, cids }`: to that one page
 * these blocks are answered with wrong bytes of the right length (a page
 * that will then hold, and give its peers, what is not the block).
 */
export const startServer = async ({ blocks, hostKey, tracker, corrupt = { who: null, cids: new Set() } }) => {
    const log = [];
    let passes = 0;
    const server = http.createServer(async (request, response) => {
        const url = new URL(request.url, "http://127.0.0.1");
        const who = whoOf(request);
        const send = (status, headers, body) => response.writeHead(status, { "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff", ...headers }).end(body);
        if (request.method !== "GET") return send(405, {}, "");
        if (url.pathname.startsWith(BLOCK_PREFIX)) {
            const cid = url.pathname.slice(BLOCK_PREFIX.length);
            const file = path.join(blocks, cid);
            if (!cidFromText(cid) || !fs.existsSync(file)) return send(404, {}, "");
            let bytes = fs.readFileSync(file);
            const lied = corrupt.who === who && corrupt.cids.has(cid);
            if (lied) {
                bytes = Buffer.from(bytes);
                // One changed byte, the last: enough for the id, little for a decoder.
                bytes[bytes.length - 1] ^= 0x01;
            }
            const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? "");
            const from = range ? Number(range[1]) : 0;
            const to = range && range[2] !== "" ? Math.min(Number(range[2]), bytes.length - 1) : bytes.length - 1;
            if (from > to) return send(416, { "Content-Range": `bytes */${bytes.length}` }, "");
            const body = bytes.subarray(from, to + 1);
            log.push({ door: "host: read", who, cid, range: range ? [from, to] : null, bytes: body.length, lied });
            return send(range ? 206 : 200, { "Content-Type": "application/octet-stream", "Accept-Ranges": "bytes", ...(range ? { "Content-Range": `bytes ${from}-${to}/${bytes.length}` } : {}) }, body);
        }
        if (url.pathname === "/pass") {
            // The design: only for an account that may read the manifest, with its session. Here: anyone who asks.
            const manifest = url.searchParams.get("manifest") ?? "";
            if (!cidFromText(manifest) || !fs.existsSync(path.join(blocks, manifest))) return send(404, {}, "");
            const pass = await signPass(hostKey, { id: `${++passes}`, manifest, account: who, charged: who, expires_ms: Date.now() + PASS_LIFE_MS });
            log.push({ door: "host: pass", who, cid: manifest, bytes: 0 });
            return send(200, { "Content-Type": "application/json" }, JSON.stringify({ tracker, pass, stun: [] }));
        }
        if (url.pathname === "/lib/cid.mjs") return send(200, { "Content-Type": "text/javascript" }, stripTypeScriptTypes(fs.readFileSync(CID_TS, "utf8")));
        const found = FILES[url.pathname];
        if (!found) return send(404, {}, "");
        send(200, { "Content-Type": found[0] }, fs.readFileSync(found[1]));
    });
    await new Promise((done) => server.listen(0, "127.0.0.1", done));
    return { origin: `http://127.0.0.1:${server.address().port}`, log, corrupt, close: () => new Promise((done) => (server.closeAllConnections(), server.close(done))) };
};
