// Reproduce the local browser host from the same checkout and package index as the chain kit.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { brotliDecompressSync } from "node:zlib";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
const repo = resolve(process.argv[2] || "../psibase");
const dir = fileURLToPath(new URL(".", import.meta.url));
const root = join(repo, "packages/user/Supervisor/ui/src/host");
const req = createRequire(join(repo, "packages/user/Tickets/ui/package.json"));
if (!process.versions.pnp) req(join(repo, ".pnp.cjs")).setup();
const esbuild = createRequire(req.resolve("vite"))("esbuild");
// The App Store may return the wire spelling of a tagged account.
await esbuild.build({
  entryPoints: [join(repo, "packages/shared-ui/lib/account-codec.ts")],
  outfile: join(dir, "sdk/account-codec.mjs"),
  bundle: true,
  format: "esm",
  target: "es2022",
  absWorkingDir: repo,
});
const pkgs = process.env.PSIBASE_PACKAGE_DIR || join(repo, "build/share/psibase/packages");
const manifest = JSON.parse(readFileSync(join(pkgs, "index.json")));
const lock = {};
const hash = (a) => createHash("sha256").update(a).digest("hex");
for (const name of ["Supervisor", "Tickets", "Tokens", "Nft"]) {
  const app = name.toLowerCase(),
    record = manifest.find((x) => x.name === name);
  const file = join(pkgs, record.file);
  if (hash(readFileSync(file)) !== record.sha256)
    throw Error("Package mismatch " + name);
  const path =
    "site/" +
    app +
    "/" +
    (app === "supervisor" ? "supervisor.wasm" : "client/client-plugin.wasm");
  const wasm = brotliDecompressSync(
    execFileSync("/usr/bin/unzip", ["-p", file, path + ".br"]),
  );
  if (app === "tickets") {
    // The archived native release is a migration fixture. The installed
    // plugin must instead match the reviewed client API for this SDK.
    const catalog = JSON.parse(readFileSync(join(dir, "sdk/client-api.json")));
    if (catalog.accounts?.tickets?.sha256 !== hash(wasm))
      throw Error("Tickets plugin differs from the reviewed client");
  } else writeFileSync(join(dir, "sdk", app + ".wasm"), wasm);
  lock[app] = {
    pkg: name,
    version: record.version,
    packageSHA256: record.sha256,
    sha256: hash(wasm),
    services: record.services,
  };
}
writeFileSync(join(dir, "sdk/live.lock"), JSON.stringify(lock, null, 2) + "\n");
await esbuild.build({
  absWorkingDir: repo,
  stdin: {
    contents: `
export {observePlugin} from "./wasm-module";
export {carrier} from '../../../../Home/ui/src/carry';
export {ClientHost, toHex, fromHex} from './host';
export {createPql} from './pql';
export {memoryOutside} from './outside-store';
export {memorySubscribed} from './subscribed';
export {memoryBackend, createTableStore} from './tables';
export {failure} from './events';
export {packBeside,unpackBeside} from '../../../../CommonApi/common/packages/common-lib/src/messaging/client-plugin';
export {accountNumberFromString, accountName} from '../../../../CommonApi/common/packages/common-lib/src/account-number';`,
    resolveDir: root,
  },
  bundle: true,
  write: true,
  format: "esm",
  platform: "browser",
  target: "es2022",
  legalComments: "inline",
  outfile: join(dir, "sdk/live-host.mjs"),
  plugins: [
    {
      name: "local-transport",
      setup(api) {
        // Inject the local event transport and local package ownership resolver only
        // in this sandbox build. ClientHost still owns subscriptions, consent, submit,
        // streams, sessions and all routing through supervisor.wasm.
        // The debugger registers the exact private module, never a name.
        // No plugin imports this callback in a normal Home session.
        api.onLoad({ filter: /\/host\/wasm-module\.ts$/ }, ({ path }) => {
          const source = readFileSync(path, "utf8");
          const marker = "const instance = await WebAssembly.instantiate(module, imports);";
          if (!source.includes(marker)) throw Error("Supervisor plugin host changed");
          return {loader:"ts",contents:`
const observers = new WeakMap();
export function observePlugin(module,observer){ observers.set(module,observer); }
` + source.replace(marker,`
    const hook=observers.get(module);
    if(hook) imports.env={__pside_debug:(pc,reg,bits)=>hook(pc,reg,bits,data())};
    `+marker)};
        });
        api.onLoad({ filter: /\/host\/host\.ts$/ }, ({ path }) => {
          let contents = readFileSync(path, "utf8");
          for (const [a, b] of [
            ["return createEventSocket(", "return this.deps.localEvents("],
            [
              "return readVerifiers(app,",
              "return this.deps.localVerifiers(app,",
            ],
          ]) {
            if (contents.split(a).length !== 2)
              throw Error("Supervisor changed: " + a);
            contents = contents.replace(a, b);
          }
          return { contents, loader: "ts" };
        });
      },
    },
  ],
});
