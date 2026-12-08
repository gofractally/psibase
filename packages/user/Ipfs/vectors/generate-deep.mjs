// Regenerates deep.json: the ids of LARGE files, from the same two IPFS
// implementations as generate.mjs, set up the same way (the profile
// `unixfs-v1-2025`, every option given one by one: tools.mjs).
//
//   REF=<ref> REPOS=<repos> node <this file> > deep.json
//
// Nothing is written anywhere: kubo is run with -n (hash only) and reads
// the input from a pipe; the importer is given a store that keeps nothing.
// An input is `size` bytes, either all zero (every chunk is the same, so
// anyone can compute the id from one chunk's hash) or the pattern of
// vectors.json (which repeats every 4096 chunks).
//
// At 1,024 links a node a tree of THREE levels starts at 1024 x 1024 + 1
// chunks: 1 TiB and a chunk. The inputs here are about 30 GB (a root over
// 30 nodes: a quarter of an hour for the three);
//
//   node <this file> three     the least three-level input, of zeros
//                              (1 TiB + 1 MiB through both tools: hours).
//                              deep.json's case of 3 levels is of this input,
//                              from a run of its own with the same options
//                              (its `made` field); it was added by hand.
//   node <this file> check     runs the 1025-chunk input of vectors.json
//                              through the same code, as a check of it
import { CHUNK, LINKS, kuboFile, jsFile, KUBO_FILE_FLAGS, JS_FILE_OPTIONS, tools } from './tools.mjs';

const inputs = process.argv[2] === 'check'
  ? [['pattern', (LINKS + 1) * CHUNK]]
  : process.argv[2] === 'three'
    ? [['zeros', (LINKS * LINKS + 1) * CHUNK]]
    : [['zeros', (174 * 174 + 1) * CHUNK],              // 30,277 chunks: a root over 30 nodes, the last of 581
       ['pattern', (174 * 174 + 1) * CHUNK],
       ['pattern', (174 * 174 + 174 + 2) * CHUNK + 5]];  // 30,453 chunks, the last of 5 bytes
const vectors = [];
for (const [fill, size] of inputs) {
  const [a, b] = [await kuboFile('explicit', KUBO_FILE_FLAGS, fill, size), await jsFile(JS_FILE_OPTIONS(), fill, size)];
  if (a !== b) throw new Error(`${fill} ${size}: kubo ${a}, js ${b}`);
  const chunks = Math.ceil(size / CHUNK);
  vectors.push({ fill, size, chunks, levels: chunks > LINKS * LINKS ? 3 : chunks > LINKS ? 2 : 1, cid: a });
  process.stderr.write(`${fill} ${size} ${a}\n`);
}
const made = tools();
console.log(JSON.stringify({
  parameters: 'as vectors.json; large files. At 1024 links a node a tree of three levels starts above 1 TiB (1048577 chunks); `levels` says how many each tree here has',
  kubo: made.kubo,
  importer: made.importer,
  options: { kubo: made.options['kubo, every option'].file, importer: made.options['importer, every option'] },
  fills: { zeros: 'every byte 0', pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24' },
  vectors,
}, null, 2));
