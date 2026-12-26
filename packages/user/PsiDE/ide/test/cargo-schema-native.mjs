// Maintainer cross-check only. Run in a trusted native checkout with a
// local locked Cargo mirror and rustup's wasm32-wasip1 target installed.
// The user-facing verifier never invokes native project build scripts.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, writeFile, readFile, rm } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import {
  schemaExterns,
  schemaPaths,
  schemaGenerator,
  generateTicketSchemas,
} from "../cargo-schema.mjs";

const [, , root, ...extra] = process.argv;
if (!root || extra.length)
  throw Error(
    "Usage: node test/cargo-schema-native.mjs PATH_TO_TRUSTED_PSIBASE",
  );
const cwd = resolve(root);
const example = fileURLToPath(
  new URL("./native-ticket-reference/", import.meta.url),
);
const work = await mkdtemp(join(tmpdir(), "pside-schema-"));
const target = "wasm32-wasip1";
try {
  const stream = execFileSync(
    "cargo",
    [
      "build",
      "--locked",
      "--offline",
      "--release",
      "--lib",
      "--manifest-path",
      "packages/user/Cargo.toml",
      "--target",
      target,
      "--message-format=json-render-diagnostics",
      ...[
        "tickets",
        "r-tickets",
        "verify-tkt",
        "tickets-client-api",
        "tickets-core",
      ].flatMap((name) => ["-p", name]),
    ],
    {
      cwd,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
      stdio: ["ignore", "pipe", "inherit"],
    },
  );
  const paths = new Set(),
    libs = new Map();
  for (const line of stream.trim().split("\n")) {
    const artifact = JSON.parse(line);
    if (artifact.reason !== "compiler-artifact") continue;
    for (const file of artifact.filenames) {
      if (!/\.(rlib|dylib|so|dll|rmeta)$/.test(file)) continue;
      paths.add(dirname(file));
      if (file.endsWith(".rlib") && file.includes(target))
        libs.set(artifact.target.name, file);
    }
  }
  const source = join(work, "generator.rs"),
    output = join(work, "generator.wasm");
  await writeFile(source, schemaGenerator);
  execFileSync(
    "rustc",
    [
      "--crate-type",
      "cdylib",
      "--edition=2021",
      "--target",
      target,
      "-Cpanic=abort",
      "-Copt-level=s",
      "-Clto",
      "-Cstrip=debuginfo",
      ...[...paths].map((path) => "-Ldependency=" + path),
      ...schemaExterns.flatMap((name) => {
        assert(libs.has(name), "Missing " + name + " in Cargo artifacts");
        return ["--extern", name + "=" + libs.get(name)];
      }),
      source,
      "-o",
      output,
    ],
    { cwd, stdio: "inherit" },
  );
  const bytes = await readFile(output);
  const actual = await generateTicketSchemas(bytes);
  assert.deepEqual(actual, await generateTicketSchemas(bytes));
  assert.deepEqual([...actual.keys()].sort(), schemaPaths);
  for (const path of schemaPaths) {
    const expected = await readFile(join(example, path));
    assert(
      expected.equals(actual.get(path)),
      path + " differs from the native publication",
    );
    console.log("match", path, expected.length);
  }
} finally {
  await rm(work, { recursive: true, force: true });
}
