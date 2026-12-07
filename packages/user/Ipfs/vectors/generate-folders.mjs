// Regenerates folders.json: the content ids two real IPFS implementations give
// to FOLDERS (UnixFS directories), with the parameters of vectors.json.
//
//   mkdir -p /tmp/ipfs-svc/ref && cd /tmp/ipfs-svc/ref
//   npm install ipfs-unixfs-importer blockstore-core multiformats kubo @ipld/dag-pb
//   IPFS_PATH=/tmp/ipfs-svc/repo node_modules/.bin/ipfs init
//   IPFS_PATH=/tmp/ipfs-svc/repo KUBO=node_modules/.bin/ipfs \
//     node <this file> <an empty scratch dir> > folders.json
//
// (run with /tmp/ipfs-svc/ref as cwd so that the packages resolve).
//
// kubo:  ipfs add -r -n -Q -H --cid-version=1 --raw-leaves --chunker=size-1048576 <dir>
//   -r  the folder and everything in it;  -H  names that begin with a dot are
//   included (without it kubo leaves them out, and the folder's id is another);
//   --cid-version=1 is the id's form for folders too; --raw-leaves and --chunker
//   change a folder's id only through the ids and sizes of the files in it.
// A file's bytes are `size` bytes of the pattern of vectors.json.
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { writeFileSync, mkdirSync, readFileSync } from 'node:fs';
import path from 'node:path';

const require = createRequire(path.join(process.cwd(), 'x.js'));
const { importer } = await import(require.resolve('ipfs-unixfs-importer'));
const { MemoryBlockstore } = await import(require.resolve('blockstore-core'));
const { fixedSize } = await import(require.resolve('ipfs-unixfs-importer/chunker'));

const CHUNK = 1048576;
function pattern(size) {
  const out = new Uint8Array(size);
  for (let i = 0; i < size; i++) out[i] = Math.imul(i, 0x9e3779b1) >>> 24;
  return out;
}

// The tools make a sharded (HAMT) directory, which this store refuses, when the
// sum over the entries of (bytes of the name + bytes of the child's id, 36)
// is MORE than 262,144. `many(n, last)`: n files `f000000`… (7 + 36 = 43 each)
// and one whose name is `last` bytes long.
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
  { name: 'at the bound: 6095 entries of 43 and one of 59: 262,144', repeat: [6095, 23] },
  { name: 'one byte over the bound: the tools make a sharded directory', repeat: [6095, 24], refused: true },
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
  const kubo = execFileSync(process.env.KUBO, ['add', '-r', '-n', '-Q', '-H', '--cid-version=1', '--raw-leaves', '--chunker=size-1048576', root], { maxBuffer: 1 << 28 }).toString().trim();
  let js;
  for await (const entry of importer(input, new MemoryBlockstore(), {
    cidVersion: 1, rawLeaves: true, maxChildrenPerNode: 174, chunker: fixedSize({ chunkSize: CHUNK }), wrapWithDirectory: false,
  })) js = entry.cid.toString();
  if (js !== kubo) throw new Error(`${c.name}: kubo ${kubo}, js ${js}`);
  const row = { name: c.name };
  if (c.repeat) row.repeat = { count: c.repeat[0], last: c.repeat[1] };
  else { row.files = files; row.folders = c.folders; }
  if (c.refused) row.refused = true;
  row.cid = kubo;
  // The block itself, as kubo stores it (added for real, to the scratch repository), for the small cases.
  if (!c.repeat && files.length <= 18) {
    execFileSync(process.env.KUBO, ['add', '-r', '-Q', '-H', '--offline', '--cid-version=1', '--raw-leaves', '--chunker=size-1048576', root], { maxBuffer: 1 << 28 });
    row.block = execFileSync(process.env.KUBO, ['block', 'get', kubo], { maxBuffer: 1 << 28 }).toString('hex');
  }
  out.push(row);
}
console.log(JSON.stringify({
  parameters: 'UnixFS directory, dag-pb, CIDv1, sha2-256, base32 lower case; files as in vectors.json',
  kubo: execFileSync(process.env.KUBO, ['version', '-n']).toString().trim(),
  importer: JSON.parse(readFileSync(path.join(process.cwd(), 'node_modules/ipfs-unixfs-importer/package.json'))).version,
  pattern: 'byte i = (i * 2654435761 mod 2^32) >> 24',
  repeat: 'count files f000000… of 1 byte, and one file of 1 byte whose name is `last` times z',
  folders: out,
}, null, 2));
