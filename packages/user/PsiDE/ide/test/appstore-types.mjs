// Run on a source-bearing App Store build. Exercise both the editor's
// pre-build hints and the authoritative post-build client schema.
import assert from "node:assert/strict";
import { readTree } from "../host.mjs";
import { checkTypes, languageSession, emitModule } from "../typecheck.mjs";

if (!process.argv[2]) throw Error("Usage: node test/appstore-types.mjs APPSTORE_RELEASE");
const artifacts = await readTree(process.argv[2]);
const project = new Map([...artifacts].filter(([p])=>p.startsWith("source/"))
  .map(([p,b])=>[p.slice("source/".length),b]));
const decode = data => new TextDecoder().decode(data);
const encode = value => new TextEncoder().encode(value);
const approval = "approval/approve.ts";
assert(project.has(approval), "Choose the TypeScript App Store release");
assert.deepEqual(
  new Uint8Array(artifacts.get("site/approve.js")),
  await emitModule(approval,project.get(approval)),
);
for (const inputs of [artifacts,undefined]) {
  const result = await checkTypes(project,inputs);
  assert(result.ok,result.message);
  assert(result.checked >= 56);
}

const service = await languageSession(project,artifacts);
function definition(path, token, suffix) {
  const offset = decode(project.get(path)).indexOf(token);
  assert(offset >= 0,token);
  const result = service.query({kind:"definition",path,offset});
  assert(result.items.some(i => i.path.endsWith(suffix)),token+" → "+suffix);
}
definition("ui/src/main.tsx","StorePlugin","ui/src/lib/plugin.ts");
definition("ui/src/main.tsx","ThemeProvider","ui/shared/components/theme-provider.tsx");
definition("ui/src/components/developer.tsx","releaseMethods","ui/reader/developer-reader.d.mts");
definition(approval,"clientPlugin","client-plugin.d.ts");
definition(approval,"Methods","/interfaces/appstore/index.d.ts");

const negative = new Map(project);
negative.set("ui/src/negative.ts",encode(`
import type { Methods } from "@psibase/appstore";
import { NoSuchIcon } from "lucide-react";
import { queryClient } from "@shared/lib/query-client";
const row: Methods["review"]["args"] = { account:"test", stars:"5", text:"ok" };
queryClient.resetMissing();
`));
const {ok,message} = await checkTypes(negative,artifacts);
assert(!ok);
assert.match(message,/TS2305.*NoSuchIcon/);
assert.match(message,/TS2322.*number/);
assert.match(message,/TS2339.*resetMissing/);

const changed = new Map(artifacts);
const key = "schema/client-api.json";
const client = JSON.parse(decode(artifacts.get(key)));
client.methods.find(m=>m.name==="review").args.find(arg=>arg.name==="stars").type = "String";
changed.set(key,encode(JSON.stringify(client)));
await assert.rejects(()=>checkTypes(project,changed),/pinned client interface differs/);
console.log("App Store type checks passed including alias resolution, approval emit and ABI mismatch");
