// What the three generators share: the two IPFS implementations, set up
// for the profile `unixfs-v1-2025` (IPIP-0499), and the test inputs.
//
//   REF    a directory with node_modules (ipfs-unixfs-importer, kubo, …)
//   REPOS  a directory with two kubo repositories:
//            explicit  every Import option set one by one (setup-explicit.sh)
//            profile   `ipfs config profile apply unixfs-v1-2025`, nothing else
import { createRequire } from 'node:module';
import { spawn, execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { once } from 'node:events';
import path from 'node:path';

const REF = process.env.REF ?? process.cwd();
const REPOS = process.env.REPOS;
if (!REPOS) throw new Error('REPOS: the directory of the two kubo repositories');
export const KUBO = process.env.KUBO ?? path.join(REF, 'node_modules/.bin/ipfs');

const require = createRequire(path.join(REF, 'x.js'));
export const { importer } = await import(require.resolve('ipfs-unixfs-importer'));
const { fixedSize } = await import(require.resolve('ipfs-unixfs-importer/chunker'));
const { balanced } = await import(require.resolve('ipfs-unixfs-importer/layout'));

export const CHUNK = 1048576;
export const LINKS = 1024;
export const FOLDER_BYTES = 262144;

// kubo: every option that has a flag, as a flag (the repository `explicit`
// has every option as configuration too: setup-explicit.sh).
export const KUBO_FILE_FLAGS = ['--cid-version=1', '--hash=sha2-256', '--raw-leaves', '--chunker=size-1048576', `--max-file-links=${LINKS}`];
// -r  the folder and everything in it;  -H  names that begin with a dot are
// included (the profile leaves them out unless asked: a choice of what is
// added, not of how it is hashed);  --empty-dirs is kubo's default, stated.
// No flag sets how a directory's size is measured (the serialized node,
// `block`) or its bound: those are configuration (setup-explicit.sh).
export const KUBO_FOLDER_FLAGS = [...KUBO_FILE_FLAGS, '-r', '-H', '--empty-dirs=true', '--max-directory-links=0', '--max-hamt-fanout=256'];

// The importer: every option one by one. (`maxChildrenPerNode` is an option
// of the LAYOUT: at the top level the importer ignores it.)
export const JS_FILE_OPTIONS = () => ({
  cidVersion: 1, rawLeaves: true, leafType: 'file', reduceSingleLeafToSelf: true,
  layout: balanced({ maxChildrenPerNode: LINKS }), chunker: fixedSize({ chunkSize: CHUNK }),
  fieldOrder: 'links-first', wrapWithDirectory: false,
});
export const JS_FOLDER_OPTIONS = () => ({ ...JS_FILE_OPTIONS(), shardSplitStrategy: 'block-bytes', shardSplitThresholdBytes: FOLDER_BYTES, shardFanoutBits: 8 });
export const JS_OPTIONS_AS_TEXT = "cidVersion: 1, rawLeaves: true, leafType: 'file', reduceSingleLeafToSelf: true, layout: balanced({ maxChildrenPerNode: 1024 }), chunker: fixedSize({ chunkSize: 1048576 }), fieldOrder: 'links-first', wrapWithDirectory: false; for folders also shardSplitStrategy: 'block-bytes', shardSplitThresholdBytes: 262144, shardFanoutBits: 8";

// byte i of every input: the top byte of i * 2654435761 (mod 2^32).
export function pattern(size) {
  const out = new Uint8Array(size);
  for (let i = 0; i < size; i++) out[i] = Math.imul(i, 0x9e3779b1) >>> 24;
  return out;
}

// An input, a chunk at a time: `zeros` or the pattern.
export function* chunksOf(fill, size) {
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

export function kuboEnv(repo) {
  return { ...process.env, IPFS_PATH: path.join(REPOS, repo) };
}

// The id kubo gives the input, which it reads from a pipe and does not keep.
export async function kuboFile(repo, flags, fill, size) {
  const child = spawn(KUBO, ['add', '-n', '-Q', ...flags], { stdio: ['pipe', 'pipe', 'inherit'], env: kuboEnv(repo) });
  let out = '';
  child.stdout.on('data', (d) => { out += d; });
  for (const chunk of chunksOf(fill, size)) {
    if (!child.stdin.write(chunk)) await once(child.stdin, 'drain');
  }
  child.stdin.end();
  await once(child, 'close');
  return out.trim();
}

export const nothing = () => ({ put: async (cid) => cid, has: async () => false, get: async () => { throw new Error('nothing is kept'); } });

export async function jsFile(options, fill, size) {
  let cid;
  for await (const entry of importer([{ content: (async function* () { yield* chunksOf(fill, size); })() }], nothing(), options)) cid = entry.cid.toString();
  return cid;
}

// What made the vectors: names, versions, and every option.
export function tools() {
  const config = (repo) => JSON.parse(execFileSync(KUBO, ['config', 'Import'], { env: kuboEnv(repo) }).toString());
  return {
    kubo: execFileSync(KUBO, ['version', '-n'], { env: kuboEnv('profile') }).toString().trim(),
    importer: JSON.parse(readFileSync(path.join(REF, 'node_modules/ipfs-unixfs-importer/package.json'))).version,
    options: {
      'kubo, every option': {
        file: `ipfs add -n -Q ${KUBO_FILE_FLAGS.join(' ')} (the input on stdin)`,
        folder: `ipfs add -n -Q ${KUBO_FOLDER_FLAGS.join(' ')} <dir>`,
        'ipfs config Import (set key by key: setup-explicit.sh)': config('explicit'),
      },
      'kubo, the profile': {
        setup: 'ipfs config profile apply unixfs-v1-2025',
        file: 'ipfs add -n -Q (the input on stdin)',
        folder: 'ipfs add -n -Q -r -H <dir>',
        'ipfs config Import (as the profile left it)': config('profile'),
      },
      'importer, every option': JS_OPTIONS_AS_TEXT,
      'importer, the profile': "profile: 'unixfs-v1-2025' (and wrapWithDirectory: false)",
    },
  };
}
