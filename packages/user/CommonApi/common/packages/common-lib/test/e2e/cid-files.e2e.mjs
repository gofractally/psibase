// THE CHECK AGAINST A LIVE CHAIN: the id src/cid.ts gives a byte string is
// the handle the chain's own Files (the `ipfs` service) gives the same
// bytes, for a file of one raw chunk and for a file that is a tree.
//
// It writes files of a known pattern into a new directory, uploads them
// with the command-line tool (`psibase files upload`, which sends the
// bytes as they are: nothing here ends in `.br`), reads the folder's
// listing from Files (GET /@<account>/<folder>: each entry's `handle`), and
// compares each handle with the id computed here. It is not run by
// `yarn test` (it needs a chain); run it by hand:
//
//   PSIBASE=<the psibase tool, or a wrapper> API=<the node's address> \
//   FILES=https://ipfs.<root host>[:port] ACCOUNT=<an account the tool may act as> \
//   [CONNECT=127.0.0.1] [NODE_EXTRA_CA_CERTS=<a development CA>] \
//   node test/e2e/cid-files.e2e.mjs
//
// The account pays for about 6.3 MiB of files under /cid-check, which stay
// (remove them with Files when done). Exit status 0: every id is equal.
import { execFileSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import https from "node:https";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { CHUNK, fileCid } = await import("../../src/cid.ts");

const need = (name) => process.env[name] ?? (console.error(`set ${name} (see the top of this file)`), process.exit(2));
const PSIBASE = need("PSIBASE");
const API = need("API");
const FILES = new URL(need("FILES"));
const ACCOUNT = need("ACCOUNT");
const CONNECT = process.env.CONNECT;
const FOLDER = "cid-check";

// Bytes nobody else has stored: a pattern from a seed.
const bytes = (size, seed) => {
    const out = new Uint8Array(size);
    let x = seed >>> 0;
    for (let i = 0; i < size; i++) {
        x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
        out[i] = x >>> 24;
    }
    return out;
};

// Under one chunk, exactly one chunk (still raw), one byte over (the
// smallest tree), and a tree of four chunks whose last is short.
const files = [
    ["one-byte.bin", 1],
    ["small.bin", 700_001],
    ["one-chunk.bin", CHUNK],
    ["one-over.bin", CHUNK + 1],
    ["tree.bin", 3 * CHUNK + 400_001],
].map(([name, size], i) => ({ name, size, bytes: bytes(size, 0x9e3779b9 + i) }));

const dir = mkdtempSync(join(tmpdir(), "cid-check-"));
for (const f of files) writeFileSync(join(dir, f.name), f.bytes);
execFileSync(PSIBASE, ["files", "upload", dir, "-S", ACCOUNT, "--to", `/${FOLDER}`, "-a", API], { stdio: ["ignore", "inherit", "inherit"] });

const get = (path) =>
    new Promise((resolve, reject) => {
        const secure = FILES.protocol === "https:";
        const port = FILES.port || (secure ? 443 : 80);
        const request = (secure ? https : http).request(
            {
                host: CONNECT ?? FILES.hostname,
                servername: FILES.hostname,
                port,
                path,
                method: "GET",
                headers: { Host: FILES.host, Accept: "application/json" },
            },
            (reply) => {
                const parts = [];
                reply.on("data", (part) => parts.push(part));
                reply.on("end", () => resolve({ status: reply.statusCode, body: Buffer.concat(parts) }));
            },
        );
        request.on("error", reject);
        request.end();
    });

const listing = await get(`/@${ACCOUNT}/${FOLDER}`);
if (listing.status !== 200) {
    console.error(`Files answered ${listing.status} for the folder: ${listing.body.toString().slice(0, 300)}`);
    process.exit(1);
}
const listed = JSON.parse(listing.body.toString());
const entries = listed.entries ?? listed.files ?? listed;
let differ = 0;
for (const f of files) {
    const mine = await fileCid(f.bytes);
    const entry = entries.find((e) => e.name === f.name);
    const theirs = entry?.handle;
    // And the bytes Files serves under that handle are the bytes sent.
    const back = theirs ? await get(`/ipfs/${theirs}`) : null;
    const same = back?.status === 200 && Buffer.compare(back.body, Buffer.from(f.bytes)) === 0;
    const equal = mine === theirs && same;
    if (!equal) differ++;
    console.log(
        `${equal ? "EQUAL " : "DIFFER"} ${f.name} ${f.size} bytes (${f.size <= CHUNK ? "one raw chunk" : `a tree of ${Math.ceil(f.size / CHUNK)} chunks`})\n` +
            `       module ${mine}\n       Files  ${theirs ?? "(not listed)"}${entry?.encoding ? ` encoding ${entry.encoding}` : ""}${same ? "" : "   THE BYTES SERVED ARE NOT THE BYTES SENT"}`,
    );
}
console.log(differ === 0 ? `ALL ${files.length} EQUAL` : `${differ} OF ${files.length} DIFFER`);
process.exit(differ === 0 ? 0 : 1);
