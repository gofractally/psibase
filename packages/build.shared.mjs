import { createHash } from 'crypto';
import fs from 'fs';
import path from 'path';

// Directories that hold what a build writes, or what a package manager
// installed: never a source of the build.
const NOT_SOURCE = new Set(['target', '.tmp', 'dist', '.vite-cache', '.svelte-kit', 'node_modules']);

// A file a build writes into a directory that holds sources, known by the
// end of its name, and never a source either: what `tsc -b` keeps of a
// check, beside a tsconfig.json that names no other place for it (the
// shared page library's, in the folder every page is built from).
const NOT_SOURCE_FILE = /\.tsbuildinfo$/;

// What a tool of the build generates is not a source of the build. Every
// build writes it again, from sources that are read here themselves: read
// as a source too, it would differ after the build that follows a change
// of one of those, and the next run would build once more for nothing.
// Today that is one file: the bindings cargo-component writes into a
// crate's folder, src/bindings.rs, from the crate's wit files and its
// Cargo.toml, before cargo compiles the crate (git ignores the file, and no
// checkout has it). It is known by its place, directly in a folder named
// src, where that tool puts it: a bindings.rs anywhere else is a file a
// person keeps, and is read.
const GENERATED_FILE = /(^|[\\/])src[\\/]bindings\.rs$/;

// The settings rustup and cargo take from a folder for every build that is
// started in it or below it: which compiler builds, and for which target
// and with which flags.
const RUST_SETTINGS = ['rust-toolchain.toml', 'rust-toolchain', '.cargo/config.toml'];

// What cargo compiled a crate from, read from the dep-info file it writes
// beside the crate's output (`<name>.d`): one rule in make's form,
// `<output>: <file> <file> ...`, with full paths and a space in a name
// written `\ `. It lists every source file of the crate and of its path
// dependencies, their build scripts and macro crates included, and what a
// build script asks to be told of.
//
// Answers { sources }: the listed files that are sources of the page in
// `projectDir` beside the page's own, and every Cargo.toml above each of
// them, up to `rootDir`. (The features and versions a crate asks for are
// in no .rs file, and its Cargo.toml can take them from its workspace's:
// `workspace = true`.) A listed file is not among them when it is
//   - in `projectDir`: the page's directory is the page's to name as a
//     source, and what cargo lists from the target folder in it, a build
//     script wrote;
//   - outside `rootDir`: what cargo takes from a registry is pinned, by
//     version and checksum, in the crate's Cargo.lock, which is in the
//     page's directory;
//   - a crate's generated bindings (GENERATED_FILE), wherever the crate
//     is: cargo compiles them, so it lists them, and what they are
//     generated from is the source. Of the page's own crate that is read
//     with the page's directory. The wit files of a crate elsewhere are in
//     no dep-info file: a page whose module is built from such a crate
//     names that crate's wit folder on its build line.
//
// Or answers { refused }, a clause that says why no list is taken from the
// file: it is not there, it is not such a file, or it was written in
// another place. (A tree that is copied or moved with its target folder
// holds the paths of the tree it came from, none of them under this one's
// root: taken as it is, it would say that the page has no source outside
// its directory.)
function rustSources(depInfo, projectDir, rootDir) {
  const name = path.relative(projectDir, depInfo);
  if (!fs.existsSync(depInfo)) return { refused: `there is no dep-info file at ${name}` };
  const within = (dir, file) => file.startsWith(dir + path.sep);
  const sources = new Set();
  // The directories whose Cargo.toml has been looked for.
  const climbed = new Set();
  let rules = 0;
  // (A rule may go on after a `\` that ends a line; cargo writes one line.)
  for (const line of fs.readFileSync(depInfo, 'utf-8').replace(/\\\r?\n/g, ' ').split('\n')) {
    const [output, ...files] = line.trim().split(/(?<!\\) +/).map((word) => word.replace(/\\ /g, ' '));
    if (!output || output.startsWith('#')) continue;
    if (!output.endsWith(':')) return { refused: `${name} is not a dep-info file as cargo writes one` };
    rules++;
    const made = output.slice(0, -1);
    if (path.dirname(made) !== path.dirname(depInfo)) {
      return { refused: `${name} was written in another place (it is not beside ${made}, the output it names)` };
    }
    for (const listed of files) {
      if (!path.isAbsolute(listed)) return { refused: `${name} lists ${listed}, which is not a full path` };
      const file = path.normalize(listed);
      if (within(projectDir, file) || !within(rootDir, file) || GENERATED_FILE.test(file)) continue;
      sources.add(file);
      for (let dir = path.dirname(file); !climbed.has(dir); dir = path.dirname(dir)) {
        climbed.add(dir);
        const manifest = path.join(dir, 'Cargo.toml');
        if (fs.existsSync(manifest)) sources.add(manifest);
        if (dir === rootDir) break;
      }
    }
  }
  if (!rules) return { refused: `${name} is not a dep-info file as cargo writes one` };
  return { sources: [...sources] };
}

// Decides whether the build of `projectDir` can be skipped: it can when
// every output is there and no source differs, by content, from the
// sources of the last build that succeeded.
//
// `buildDirs` are the sources, each { source, output }: a file or a
// directory the build is made from, and, where one is named, the folder
// the build writes. A folder named as an output is left out where a source
// directory holds it, as the folders of NOT_SOURCE are.
//
// Returns:
//   skip     - true when there is nothing to build
//   inputs() - every file read and every directory listed to decide, as
//              they are when it is called: after record(), with what the
//              build was the first to list. A build system that watches
//              these (the depfile written by if-build-needed.mjs) starts
//              this script again exactly when the decision could change.
//   forget() - to be called before the build starts: removes what record()
//              stored, if anything. Only a build that ended then leaves a
//              record: one that was stopped midway, with its output half
//              written, is built again whatever its sources are by then.
//   record() - to be called after the build succeeded: stores the sources'
//              hashes, as they were before the build; and, of a file the
//              build wrote among the sources in `projectDir`, as the build
//              left it. A build that failed stores nothing, so the next
//              run builds again.
//
// `implied` is for what a source reaches by a path that leaves every
// listed directory: each entry is { mark, source }, and `source` (a file
// or a directory) is a source of this build too when a file of
// `buildDirs` has the text `mark` in it. An implied source that is not
// there is left out: the build that needs it fails by itself, and one
// that only mentions it needs nothing.
//
// `rust` is for a build that compiles a Rust crate: { depInfo, rootDir },
// the dep-info file cargo writes for the crate and the root of the source
// tree. What that file lists (rustSources, above) is a source of this
// build too, and so are the settings of rustup and cargo in the folders
// above `projectDir` (RUST_SETTINGS), which no such file lists. The
// dep-info file itself is read for its list and is not hashed: the
// build writes it. Where no list can be taken from it, the build is
// needed: the crate has not been built here, and there is no telling what
// it is compiled from. The build writes the list anew, and it is the new
// one that record() stores and inputs() then answers; a build that leaves
// no list ends the process with an error, and nothing is stored.
export function checkBuild(projectDir, buildDirs = [], implied = [], rust) {
  // Validate source directories and output parent directories exist
  for (const { source, output } of buildDirs) {
    if (!fs.existsSync(source)) {
      console.error(`Error: Source directory does not exist: ${path.relative(projectDir, source)}`);
      process.exit(1);
    }
    // Source-only entries (no output, e.g. shared-ui consumed via path aliases) skip output validation
    if (!output) continue;
    const outputParent = path.dirname(output);
    if (!fs.existsSync(outputParent)) {
      console.error(`Error: Output parent directory does not exist: ${path.relative(projectDir, outputParent)}`);
      process.exit(1);
    }
  }

  // The folders this call names as outputs. What a build writes into one
  // is no source of it, whatever the folder is called and wherever a source
  // holds it: read as one, it would differ after every build that writes
  // it anew, and the next run would build again for nothing.
  const outputs = new Set(buildDirs.map(({ output }) => output).filter(Boolean));

  // The marks of `implied` found so far, looked for in the listed sources
  // only (not in an implied source's own files).
  const found = new Set();
  let marks = implied.map(({ mark }) => mark);

  // What is read goes `into` a pair { hashes, inputs }: the hash of every
  // file, by its path from `projectDir`, and what a build system is to
  // watch.
  function hashFile(file, into) {
    into.inputs.add(file);
    const content = fs.readFileSync(file);
    for (const mark of marks) {
      if (!found.has(mark) && content.includes(mark)) found.add(mark);
    }
    const hash = createHash('md5');
    hash.update(content);
    into.hashes.set(path.relative(projectDir, file), hash.digest('hex'));
  }

  function calculateFileHashes(dir, into) {
    if (!fs.statSync(dir).isDirectory()) {
      // A single file named as a source
      hashFile(dir, into);
      return;
    }
    // The directory itself is an input: a file added to it or removed
    // from it changes the directory's time, not any listed file's.
    into.inputs.add(dir);
    for (const item of fs.readdirSync(dir)) {
      const filePath = path.join(dir, item);
      if (fs.statSync(filePath).isDirectory()) {
        if (NOT_SOURCE.has(item) || outputs.has(filePath)) continue;
        calculateFileHashes(filePath, into);
      } else if (!NOT_SOURCE_FILE.test(item) && !GENERATED_FILE.test(filePath)) {
        hashFile(filePath, into);
      }
    }
  }

  // Calculate hashes for all source directories
  const listed = { hashes: new Map(), inputs: new Set() };
  for (const { source } of buildDirs) {
    calculateFileHashes(source, listed);
  }
  // ...and for what those sources reach outside them
  marks = [];
  for (const { mark, source } of implied) {
    if (found.has(mark) && fs.existsSync(source)) {
      calculateFileHashes(source, listed);
    }
  }

  // ...and, for a build that compiles Rust, for the settings its cargo is
  // started under: the files of RUST_SETTINGS in every folder above
  // `projectDir`, up to the root of the tree. (Those in `projectDir` are
  // read with it.) No dep-info file lists them, and the module differs
  // when one of them does. Only the ones that are there are read and
  // named for the build system: one that comes where there was none is a
  // source from the next run on.
  if (rust) {
    const inTree = (dir) => dir === rust.rootDir || dir.startsWith(rust.rootDir + path.sep);
    for (let dir = path.dirname(projectDir); inTree(dir); dir = path.dirname(dir)) {
      for (const settings of RUST_SETTINGS) {
        const file = path.join(dir, settings);
        if (fs.existsSync(file)) calculateFileHashes(file, listed);
      }
      if (dir === rust.rootDir) break;
    }
  }

  // ...and for what the dep-info file lists. Each of those is read once,
  // the first time it is listed: one that the list has before the build
  // and after it keeps the hash from before, as the sources above do, so a
  // file that changes while the build runs differs at the next run. (One
  // that the build is the first to list is read after it: there was no
  // telling before.) A listed file that is not there has no hash, and the
  // page is built when it comes; for the build system the nearest directory
  // above it that is there is named, whose time changes then. The file
  // itself is not named: a step made from a file that is never there
  // starts at every build.
  const readOf = new Map();
  const read = (source) => {
    if (!readOf.has(source)) {
      const into = { hashes: new Map(), inputs: new Set() };
      if (fs.existsSync(source)) {
        calculateFileHashes(source, into);
      } else {
        let dir = path.dirname(source);
        while (!fs.existsSync(dir)) dir = path.dirname(dir);
        into.inputs.add(dir);
      }
      readOf.set(source, into);
    }
    return readOf.get(source);
  };
  let rustList = rust ? rustSources(rust.depInfo, projectDir, rust.rootDir) : { sources: [] };

  // All that this build is made from, by the list as it is now.
  const sourcesNow = () => {
    const hashes = new Map();
    const inputs = new Set(listed.inputs);
    // The dep-info file is read to decide, so it is watched; it is no
    // source, and has no hash.
    if (rust) inputs.add(rust.depInfo);
    for (const source of rustList.sources ?? []) {
      const { hashes: sourceHashes, inputs: sourceInputs } = read(source);
      for (const [file, hash] of sourceHashes) hashes.set(file, hash);
      for (const input of sourceInputs) inputs.add(input);
    }
    for (const [file, hash] of listed.hashes) hashes.set(file, hash);
    return { hashes, inputs };
  };
  const currentFileHashes = sourcesNow().hashes;

  const cacheFile = path.resolve(projectDir, '.vite-cache/hash.json');
  const record = () => {
    if (rust) {
      rustList = rustSources(rust.depInfo, projectDir, rust.rootDir);
      if (rustList.refused) {
        console.error(
          `Error: the build ended and ${rustList.refused} (--rust-dep-info). ` +
            'What the Rust in this build was compiled from is not known, so the build is not recorded.',
        );
        process.exit(1);
      }
    }
    // What the build wrote among its own sources, of what no rule above
    // leaves out (NOT_SOURCE, NOT_SOURCE_FILE, GENERATED_FILE, the output
    // folders): the file of a tool that is not named here. The build runs
    // in `projectDir`: a file that is in a source directory there now, and
    // was not when the directories were listed, before the build, the build
    // wrote. It is recorded as the build left it. Left out, it is a
    // file the record does not know at the next run, and the page is built
    // a second time with nothing changed. A file that was listed keeps the
    // hash from before the build. A file that comes to a source directory
    // outside `projectDir` while the build runs is not recorded: another
    // step or a person wrote it, and the next run builds for it. (In
    // `projectDir` a person's new file is not told apart from the build's
    // while the build runs; from its end on it is.)
    const inProject = (source) => source === projectDir || source.startsWith(projectDir + path.sep);
    const after = { hashes: new Map(), inputs: new Set() };
    for (const { source } of buildDirs) {
      if (inProject(source) && fs.existsSync(source)) calculateFileHashes(source, after);
    }
    for (const [file, hash] of after.hashes) {
      if (!listed.hashes.has(file)) listed.hashes.set(file, hash);
    }
    for (const input of after.inputs) listed.inputs.add(input);
    fs.mkdirSync(path.dirname(cacheFile), { recursive: true });
    fs.writeFileSync(cacheFile, JSON.stringify({
      fileHashes: Object.fromEntries(sourcesNow().hashes)
    }));
  };
  const forget = () => {
    fs.rmSync(cacheFile, { force: true });
  };
  const result = (skip) => ({ skip, inputs: () => [...sourcesNow().inputs], record, forget });

  // Skip if PSIREBUILD is set to true
  if (process.env.PSIREBUILD === 'true') {
    console.log('No-rebuild functionality disabled (PSIREBUILD=true)');
    return result(false);
  }

  // Check if any output directories are missing or empty
  for (const { output } of buildDirs) {
    if (!output) continue;
    if (!fs.existsSync(output) || fs.readdirSync(output).length === 0) {
      console.log(`Building (${path.relative(projectDir, output)} folder missing or empty)`);
      return result(false);
    }
  }

  if (rustList.refused) {
    console.log(`Building (${rustList.refused})`);
    return result(false);
  }

  let previousFileHashes = new Map();
  try {
    if (fs.existsSync(cacheFile)) {
      const cache = JSON.parse(fs.readFileSync(cacheFile, 'utf-8'));
      previousFileHashes = new Map(Object.entries(cache.fileHashes || {}));
    }
  } catch (e) {
    console.warn('Error reading cache file', e);
  }

  // Find changed files
  const changedFiles = [];
  for (const [filePath, currentHash] of currentFileHashes) {
    const previousHash = previousFileHashes.get(filePath);
    if (!previousHash || previousHash !== currentHash) {
      changedFiles.push(filePath);
    }
  }

  // Check for deleted files
  for (const [filePath] of previousFileHashes) {
    if (!currentFileHashes.has(filePath)) {
      changedFiles.push(filePath + ' (deleted)');
    }
  }

  if (changedFiles.length === 0) {
    console.log('Not building; No source changes.');
    return result(true);
  }

  console.log('Rebuilding (source files changed):');
  for (const file of changedFiles) {
    console.log(`  ${file}`);
  }
  return result(false);
}
