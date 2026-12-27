// Build the trusted browser host from platform sources for a development SDK.
// The optional debugger import is supplied ONLY here, never by the real host.
// Run from this checkout with esbuild and the matching external/psio present.
import { createRequire } from "node:module";
import { build } from "esbuild";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { resolve } from "node:path";
const root = fileURLToPath(new URL("../../../../../", import.meta.url));
const source = `
export {ClientHost} from "./packages/user/Supervisor/ui/src/host/host";
export {createPql} from "./packages/user/Supervisor/ui/src/host/pql";
export {createTableStore,memoryBackend} from "./packages/user/Supervisor/ui/src/host/tables";
export {memoryOutside} from "./packages/user/Supervisor/ui/src/host/outside-store";
export {memorySubscribed} from "./packages/user/Supervisor/ui/src/host/subscribed";
export {failure} from "./packages/user/Supervisor/ui/src/host/events";
export {observePlugin} from "./packages/user/Supervisor/ui/src/host/wasm-module";
export {carrier} from "./packages/user/Home/ui/src/carry";
export {fromHex,toHex} from "./external/psio/js/src/hex";
export {packedPlugin,binaryArguments} from "./packages/user/CommonApi/common/packages/common-lib/src/packed-plugin";
export {packBeside,unpackBeside} from "./packages/user/CommonApi/common/packages/common-lib/src/messaging/client-plugin";
export {accountName,accountNumberFromString} from "./packages/shared-ui/lib/account-codec";
`;
if (!process.argv[2]) throw Error("Supply the destination SDK live-host.mjs path");
await build({
    absWorkingDir: root,
    stdin: { contents: source, resolveDir: root, loader: "ts" },
    bundle: true,
    format: "esm",
    target: "es2022",
    outfile: resolve(process.argv[2]),
    alias: { "@psibase/common-lib": resolve(root, "packages/user/CommonApi/common/packages/common-lib/src") },
    plugins: [
        {
            name: "ide-observer",
            setup(builder) {
                builder.onResolve({ filter: /^@noble\/hashes\// }, ({ path }) => ({
                    path: createRequire(import.meta.url).resolve(path),
                }));
                // PsiDE supplies both functions inside the trusted local test worker.
                // A scenario must never open a network event socket or fetch an
                // outside list of verifiers. Fail the build if either hook moves.
                builder.onLoad({ filter: /\/host\/host\.ts$/ }, async ({path}) => {
                    let contents = await readFile(path, "utf8");
                    for (const [name, local] of [["createEventSocket", "localEvents"], ["readVerifiers", "localVerifiers"]]) {
                        const call = "return " + name + "(";
                        if (contents.split(call).length !== 2) throw Error("Review test host wiring for " + name);
                        contents = contents.replace(call, "return this.deps." + local + "(");
                    }
                    return {loader:"ts", contents};
                });
                builder.onLoad({ filter: /\/host\/wasm-module\.ts$/ }, async ({ path }) => {
                    const src = await readFile(path, "utf8");
                    const call = "const instance = await WebAssembly.instantiate(module, imports);";
                    if (src.split(call).length !== 2) throw Error("Review the test debugger integration after a host change");
                    const observer = `
          const observers=new WeakMap();
          export function observePlugin(module,observer){observers.set(module,observer);}
        `;
                    const start = `
          const hook=observers.get(module);
          if(hook)imports.env={__pside_debug:(pc,reg,bits)=>hook(pc,reg,bits,data())};
        `;
                    return { loader: "ts", contents: observer + src.replace(call, start + call) };
                });
            },
        },
    ],
});
