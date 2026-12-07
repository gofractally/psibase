// Regenerates deep.json: the ids of files whose tree has three levels
// (more than 174 x 174 chunks), from the same two IPFS implementations as
// generate.mjs, set up the same way:
//
//   cd /tmp/ipfs-svc/ref      (see generate.mjs)
//   NODE_PATH=node_modules IPFS_PATH=/tmp/ipfs-svc/repo KUBO=node_modules/.bin/ipfs \
//     node <this file> > deep.json
//
// Nothing is written anywhere: kubo is run with -n (hash only) and reads
// the input from a pipe; the importer is given a store that keeps nothing.
// An input is `size` bytes, either all zero (every chunk is the same, so
// anyone can compute the id from one chunk's hash) or the pattern of
// vectors.json (which repeats every 4096 chunks). About 30 GB each: this
// takes a quarter of an hour.
//
//   node <this file> check     runs the 175-chunk input of vectors.json
//                              through the same code, as a check of it
import { createRequire } from 'node:module';
import { spawn, execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { once } from 'node:events';
import path from 'node:path';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { importer } = await import(require.resolve('ipfs-unixfs-importer'));
const { fixedSize } = await import(require.resolve('ipfs-unixfs-importer/chunker'));

const CHUNK = 1048576;
const LINKS = 174;

// The input, a chunk at a time.
function* chunksOf(fill, size) {
  const zeros = new Uint8Array(CHUNK);
  for (let at = 0; at < size; at += CHUNK) {
    const n = Math.min(CHUNK, size - at);
    if (fill === 'zeros') { yield zeros.subarray(0, n); continue; }
    const out = new Uint8Array(n);
    // (at is a multiple of 2^20: its low 32 bits are enough)
    const base = at % 4294967296;
    for (let i = 0; i < n; i++) out[i] = Math.imul(base + i, 0x9e3779b1) >>> 24;
    yield out;
  }
}

async function kubo(fill, size) {
  const child = spawn(process.env.KUBO, ['add', '-n', '-Q', '--cid-version=1', '--raw-leaves', '--chunker=size-1048576'],
    { stdio: ['pipe', 'pipe', 'inherit'] });
  let out = '';
  child.stdout.on('data', (d) => { out += d; });
  for (const chunk of chunksOf(fill, size)) {
    if (!child.stdin.write(chunk)) await once(child.stdin, 'drain');
  }
  child.stdin.end();
  await once(child, 'close');
  return out.trim();
}

async function js(fill, size) {
  const nothing = { put: async (cid) => cid, has: async () => false, get: async () => { throw new Error('nothing is kept'); } };
  let cid;
  for await (const entry of importer([{ content: (async function* () { yield* chunksOf(fill, size); })() }], nothing, {
    cidVersion: 1, rawLeaves: true, maxChildrenPerNode: LINKS, chunker: fixedSize({ chunkSize: CHUNK }), wrapWithDirectory: false,
  })) cid = entry.cid.toString();
  return cid;
}

const inputs = process.argv[2] === 'check'
  ? [['pattern', 175 * CHUNK]]
  : [['zeros', (LINKS * LINKS + 1) * CHUNK],          // the least three-level file
     ['pattern', (LINKS * LINKS + 1) * CHUNK],
     ['pattern', (LINKS * LINKS + LINKS + 2) * CHUNK + 5]];  // and one whose last nodes are not single
const vectors = [];
for (const [fill, size] of inputs) {
  const [a, b] = [await kubo(fill, size), await js(fill, size)];
  if (a !== b) throw new Error(`${fill} ${size}: kubo ${a}, js ${b}`);
  vectors.push({ fill, size, chunks: Math.ceil(size / CHUNK), cid: a });
  process.stderr.write(`${fill} ${size} ${a}\n`);
}
console.log(JSON.stringify({
  parameters: 'as vectors.json; every tree here has three levels (a root over nodes over nodes over chunks)',
  kubo: execFileSync(process.env.KUBO, ['version', '-n']).toString().trim(),
  importer: JSON.parse(readFileSync(path.join(process.cwd(), 'node_modules/ipfs-unixfs-importer/package.json'))).version,
  fills: { zeros: 'every byte 0', pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24' },
  vectors,
}, null, 2));
