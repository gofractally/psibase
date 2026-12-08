// Regenerates folders.json: the content ids two real IPFS implementations give
// to FOLDERS (UnixFS directories), with the parameters of vectors.json.
//
//   (the tools and the two kubo repositories: as generate.mjs says)
//   REF=<ref> REPOS=<repos> node <this file> <an empty scratch dir> > folders.json
//
// Each id is computed four times, as in generate.mjs: by kubo and by the
// importer, each with every option given one by one and with the profile
// `unixfs-v1-2025` by its name. The folders are written to the scratch
// directory for kubo to read (kubo is run with -n: it keeps nothing).
//
// kubo:  ipfs add -n -Q -r -H … <dir>   (tools.mjs has every flag)
//   -r  the folder and everything in it;  -H  names that begin with a dot are
//   included (without it kubo leaves them out, and the folder's id is another).
// A file's bytes are `size` bytes of the pattern of vectors.json.
import { execFileSync } from 'node:child_process';
import { writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { CHUNK, FOLDER_BYTES, KUBO, KUBO_FOLDER_FLAGS, JS_FOLDER_OPTIONS, importer, kuboEnv, nothing, pattern, tools } from './tools.mjs';

// The tools make a sharded (HAMT) directory, which this store refuses, when
// the directory's one node, serialized (dag-pb), is MORE than 262,144 bytes.
// `many(n, last)`: n files `f000000`… of 1 byte (a link of 51 bytes each) and
// one of 1 byte whose name is `last` bytes long (a link of 44 + last bytes,
// while that is under 130); the node's own data is 4 bytes.
function many(count, last) {
  const files = [];
  for (let i = 0; i < count; i++) files.push([`f${String(i).padStart(6, '0')}`, 1]);
  files.push(['z'.repeat(last), 1]);
  return files;
}

// name, files [path, size], empty folders, whether the store takes it
const cases = [
  { name: 'empty', files: [], folders: [] },
  { name: 'one file', files: [['hello.txt', 12]], folders: [] },
  {
    name: 'names that need care in sorting: case, dots, spaces, non-ASCII',
    files: [['B.txt', 1], ['a.txt', 2], ['a.b', 3], ['a-b', 4], ['a', 5], ['ab', 6], ['Z', 7], ['_x', 8], ['.hidden', 9], ['a b', 10],
      ['é.txt', 11], ['ü', 12], ['日本.txt', 13], ['~', 14], ['C', 15], ['a.', 16], ['a0', 17], ['\u{1f600}', 18]],
    folders: [],
  },
  {
    name: 'nested folders, an empty one, and a file of two chunks',
    files: [['index.html', 9], ['app.js', 1000], ['css/a.css', 3], ['css/deep/b.css', 4], ['big.bin', CHUNK + 1], ['img/dot.gif', 3], ['img/none.txt', 0]],
    folders: ['empty', 'css/none'],
  },
  { name: 'one byte under the bound: a node of 262,143 bytes', repeat: [5138, 57], bytes: FOLDER_BYTES - 1 },
  { name: 'at the bound: a node of 262,144 bytes (5138 links of 51 bytes, one of 102, and 4)', repeat: [5138, 58], bytes: FOLDER_BYTES },
  { name: 'one byte over the bound: the tools make a sharded directory', repeat: [5138, 59], bytes: FOLDER_BYTES + 1, refused: true },
  // What the profile changed: 262,144 bytes of names and ids (the measure before it), which is a node of 310,916 bytes.
  { name: 'the bound as it was measured before the profile (names and ids come to 262,144): sharded now', repeat: [6095, 23], bytes: 310916, refused: true },
];

const scratch = process.argv[2];
const out = [];
for (const [index, c] of cases.entries()) {
  const files = c.repeat ? many(...c.repeat) : c.files;
  const root = path.join(scratch, `case-${index}`);
  mkdirSync(root, { recursive: true });
  for (const folder of c.folders ?? []) mkdirSync(path.join(root, folder), { recursive: true });
  const input = [];
  for (const [name, size] of files) {
    const bytes = pattern(size);
    mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    writeFileSync(path.join(root, name), bytes);
    input.push({ path: `root/${name}`, content: bytes });
  }
  for (const folder of c.folders ?? []) input.push({ path: `root/${folder}` });
  if (input.length === 0) input.push({ path: 'root' });
  const ids = {
    'kubo, every option': execFileSync(KUBO, ['add', '-n', '-Q', ...KUBO_FOLDER_FLAGS, root], { maxBuffer: 1 << 28, env: kuboEnv('explicit') }).toString().trim(),
    'kubo, the profile': execFileSync(KUBO, ['add', '-n', '-Q', '-r', '-H', root], { maxBuffer: 1 << 28, env: kuboEnv('profile') }).toString().trim(),
  };
  for (const [how, options] of [['importer, every option', JS_FOLDER_OPTIONS()], ['importer, the profile', { profile: 'unixfs-v1-2025', wrapWithDirectory: false }]]) {
    for await (const entry of importer(input, nothing(), options)) ids[how] = entry.cid.toString();
  }
  const kubo = ids['kubo, every option'];
  for (const id of Object.values(ids)) if (id !== kubo) throw new Error(`${c.name}: ${JSON.stringify(ids)}`);
  process.stderr.write(`${c.name} ${kubo}\n`);
  const row = { name: c.name };
  if (c.repeat) row.repeat = { count: c.repeat[0], last: c.repeat[1] };
  else { row.files = files; row.folders = c.folders; }
  if (c.bytes) row.bytes = c.bytes;
  if (c.refused) row.refused = true;
  row.cid = kubo;
  // The block itself, as kubo stores it (added for real, to the scratch repository), for the small cases.
  if (!c.repeat && files.length <= 18) {
    execFileSync(KUBO, ['add', '-Q', '--offline', ...KUBO_FOLDER_FLAGS, root], { maxBuffer: 1 << 28, env: kuboEnv('explicit') });
    row.block = execFileSync(KUBO, ['block', 'get', kubo], { maxBuffer: 1 << 28, env: kuboEnv('explicit') }).toString('hex');
  }
  out.push(row);
}
console.log(JSON.stringify({
  parameters: 'IPFS profile unixfs-v1-2025 (IPIP-0499): UnixFS directory, dag-pb, CIDv1, sha2-256, base32 lower case; one node while its serialized bytes are at most 262144, sharded (HAMT, fanout 256) above; files as in vectors.json',
  ...tools(),
  agreement: 'each id was computed four times and is the same: by each tool with every option given one by one, and by each tool with the profile by its name',
  pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24',
  repeat: 'count files f000000… of 1 byte, and one file of 1 byte whose name is `last` times z; `bytes`: the serialized bytes of the directory as ONE node',
  refused: 'the id is what the tools do (a sharded directory); the store refuses the folder',
  folders: out,
}, null, 2));
