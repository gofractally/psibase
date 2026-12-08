// Regenerates vectors.json from two real IPFS implementations, each set up
// for the profile `unixfs-v1-2025` (IPIP-0499) in two ways: every option
// given one by one, and the profile by its name. All four must agree.
//
//   mkdir -p <ref> && cd <ref>
//   npm install ipfs-unixfs-importer blockstore-core multiformats kubo @ipld/dag-pb
//   # two kubo repositories of their own (never ~/.ipfs):
//   IPFS_PATH=<repos>/explicit <ref>/node_modules/.bin/ipfs init --empty-repo
//   IPFS_PATH=<repos>/profile  <ref>/node_modules/.bin/ipfs init --empty-repo
//   IPFS_PATH=<repos>/profile  <ref>/node_modules/.bin/ipfs config profile apply unixfs-v1-2025
//   sh setup-explicit.sh <ref>/node_modules/.bin/ipfs <repos>/explicit
//   REF=<ref> REPOS=<repos> node <this file> > vectors.json
//
// Nothing is written anywhere: kubo is run with -n (hash only) and reads
// the input from a pipe; the importer is given a store that keeps nothing.
// Each input is `size` bytes of the pattern below; nothing but its size is
// needed to make it again.
// vectors/xipfs-check.py then asks the node's own uploader (packages/local/XIpfs/tools/upload.py)
// for the id of each input (it makes them itself).
import { createHash } from 'node:crypto';
import { CHUNK, LINKS, chunksOf, kuboFile, jsFile, KUBO_FILE_FLAGS, JS_FILE_OPTIONS, tools } from './tools.mjs';

const sizes = [0, 1, 1000, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 5 * CHUNK + 1, 174 * CHUNK, 174 * CHUNK + 1, 175 * CHUNK,
  LINKS * CHUNK, LINKS * CHUNK + 1, (LINKS + 1) * CHUNK];
const vectors = [];
for (const size of sizes) {
  const ids = {
    'kubo, every option': await kuboFile('explicit', KUBO_FILE_FLAGS, 'pattern', size),
    'kubo, the profile': await kuboFile('profile', [], 'pattern', size),
    'importer, every option': await jsFile(JS_FILE_OPTIONS(), 'pattern', size),
    'importer, the profile': await jsFile({ profile: 'unixfs-v1-2025' }, 'pattern', size),
  };
  const cid = ids['kubo, every option'];
  for (const [how, id] of Object.entries(ids)) if (id !== cid) throw new Error(`size ${size}: ${JSON.stringify(ids)}`);
  const hash = createHash('sha256');
  for (const chunk of chunksOf('pattern', size)) hash.update(chunk);
  vectors.push({ size, sha256: hash.digest('hex'), chunks: Math.max(1, Math.ceil(size / CHUNK)), cid });
  process.stderr.write(`${size} ${cid}\n`);
}
console.log(JSON.stringify({
  parameters: 'IPFS profile unixfs-v1-2025 (IPIP-0499): CIDv1, sha2-256, raw leaves, fixed chunks of 1048576 bytes, balanced dag-pb UnixFS file, at most 1024 links a node, base32 lower case',
  ...tools(),
  agreement: 'each id was computed four times and is the same: by each tool with every option given one by one, and by each tool with the profile by its name',
  pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24',
  vectors,
}, null, 2));
