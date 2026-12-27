import { createHash } from 'crypto';
import fs from 'fs';
import path from 'path';

// Directories that hold what a build writes, or what a package manager
// installed: never a source of the build.
const NOT_SOURCE = new Set(['target', '.tmp', 'dist', '.vite-cache', '.svelte-kit', 'node_modules']);

// Decides whether the build of `projectDir` can be skipped: it can when
// every output is there and no source differs, by content, from the
// sources of the last build that succeeded.
//
// Returns:
//   skip     - true when there is nothing to build
//   inputs   - every file read and every directory listed to decide. A
//              build system that watches these (the depfile written by
//              if-build-needed.mjs) starts this script again exactly when
//              the decision could change.
//   forget() - to be called before the build starts: removes what record()
//              stored, if anything. Only a build that ended then leaves a
//              record: one that was stopped midway, with its output half
//              written, is built again whatever its sources are by then.
//   record() - to be called after the build succeeded: stores the sources'
//              hashes. A build that failed stores nothing, so the next
//              run builds again.
//
// `implied` is for what a source reaches by a path that leaves every
// listed directory: each entry is { mark, source }, and `source` (a file
// or a directory) is a source of this build too when a file of
// `buildDirs` has the text `mark` in it. An implied source that is not
// there is left out: the build that needs it fails by itself, and one
// that only mentions it needs nothing.
export function checkBuild(projectDir, buildDirs = [], implied = []) {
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

  const inputs = new Set();
  // The marks of `implied` found so far, looked for in the listed sources
  // only (not in an implied source's own files).
  const found = new Set();
  let marks = implied.map(({ mark }) => mark);

  function hashFile(file, fileHashes) {
    inputs.add(file);
    const content = fs.readFileSync(file);
    for (const mark of marks) {
      if (!found.has(mark) && content.includes(mark)) found.add(mark);
    }
    const hash = createHash('md5');
    hash.update(content);
    fileHashes.set(path.relative(projectDir, file), hash.digest('hex'));
  }

  function calculateFileHashes(dir, fileHashes) {
    if (!fs.statSync(dir).isDirectory()) {
      // A single file named as a source
      hashFile(dir, fileHashes);
      return;
    }
    // The directory itself is an input: a file added to it or removed
    // from it changes the directory's time, not any listed file's.
    inputs.add(dir);
    for (const item of fs.readdirSync(dir)) {
      const filePath = path.join(dir, item);
      if (fs.statSync(filePath).isDirectory()) {
        if (NOT_SOURCE.has(item)) continue;
        calculateFileHashes(filePath, fileHashes);
      } else {
        hashFile(filePath, fileHashes);
      }
    }
  }

  // Calculate hashes for all source directories
  const currentFileHashes = new Map();
  for (const { source } of buildDirs) {
    calculateFileHashes(source, currentFileHashes);
  }
  // ...and for what those sources reach outside them
  marks = [];
  for (const { mark, source } of implied) {
    if (found.has(mark) && fs.existsSync(source)) {
      calculateFileHashes(source, currentFileHashes);
    }
  }

  const cacheFile = path.resolve(projectDir, '.vite-cache/hash.json');
  const record = () => {
    fs.mkdirSync(path.dirname(cacheFile), { recursive: true });
    fs.writeFileSync(cacheFile, JSON.stringify({
      fileHashes: Object.fromEntries(currentFileHashes)
    }));
  };
  const forget = () => {
    fs.rmSync(cacheFile, { force: true });
  };
  const result = (skip) => ({ skip, inputs: [...inputs], record, forget });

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
