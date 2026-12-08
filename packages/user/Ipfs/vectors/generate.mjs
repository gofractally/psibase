// Regenerates vectors.json from two real IPFS implementations.
//
//   mkdir -p /tmp/ipfs-svc/ref && cd /tmp/ipfs-svc/ref
//   npm install ipfs-unixfs-importer blockstore-core multiformats kubo
//   IPFS_PATH=/tmp/ipfs-svc/repo node_modules/.bin/ipfs init
//   NODE_PATH=node_modules IPFS_PATH=/tmp/ipfs-svc/repo KUBO=node_modules/.bin/ipfs \
//     node <this file> <scratch dir> > vectors.json
//
// (run with the scratch directory as cwd so that the packages resolve).
// vectors/xipfs-check.py then asks the node's own uploader (packages/local/XIpfs/tools/upload.py)
// for the id of each input (it makes them itself; the scratch directory is not needed for it).
// Each input is `size` bytes of the pattern below; nothing but its size is
// needed to make it again.
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { writeFileSync, readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { importer } = await import(require.resolve('ipfs-unixfs-importer'));
const { MemoryBlockstore } = await import(require.resolve('blockstore-core'));
const { fixedSize } = await import(require.resolve('ipfs-unixfs-importer/chunker'));

const CHUNK = 1048576;
// byte i of every input: the top byte of i * 2654435761 (mod 2^32).
export function pattern(size) {
  const out = new Uint8Array(size);
  for (let i = 0; i < size; i++) out[i] = Math.imul(i, 0x9e3779b1) >>> 24;
  return out;
}

const sizes = [0, 1, 1000, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 5 * CHUNK + 1, 174 * CHUNK, 174 * CHUNK + 1, 175 * CHUNK];
const scratch = process.argv[2];
const vectors = [];
for (const size of sizes) {
  const bytes = pattern(size);
  const file = path.join(scratch, `in-${size}.bin`);
  writeFileSync(file, bytes);
  const kubo = execFileSync(process.env.KUBO, ['add', '-n', '-Q', '--cid-version=1', '--raw-leaves', '--chunker=size-1048576', file]).toString().trim();
  let js;
  for await (const entry of importer([{ content: bytes }], new MemoryBlockstore(), {
    cidVersion: 1, rawLeaves: true, maxChildrenPerNode: 174, chunker: fixedSize({ chunkSize: CHUNK }), wrapWithDirectory: false,
  })) js = entry.cid.toString();
  if (js !== kubo) throw new Error(`size ${size}: kubo ${kubo}, js ${js}`);
  vectors.push({ size, sha256: createHash('sha256').update(bytes).digest('hex'), chunks: Math.max(1, Math.ceil(size / CHUNK)), cid: kubo });
}
console.log(JSON.stringify({
  parameters: 'CIDv1, sha2-256, raw leaves, fixed chunks of 1048576 bytes, balanced dag-pb UnixFS file, at most 174 links a node, base32 lower case',
  kubo: execFileSync(process.env.KUBO, ['version', '-n']).toString().trim(),
  importer: JSON.parse(readFileSync(path.join(process.cwd(), 'node_modules/ipfs-unixfs-importer/package.json'))).version,
  pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24',
  vectors,
}, null, 2));
