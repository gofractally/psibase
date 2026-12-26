// Stage the desktop counterpart of the hosted editor's AI panel.
import {readFile,writeFile,copyFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {pathToFileURL} from "node:url";
import assert from "node:assert/strict";
const [ide,desk]=process.argv.slice(2).map(x=>resolve(x));
const {emitModule}=await import(pathToFileURL(join(ide,"typecheck.mjs")));
const source=await readFile(new URL("EditorLink.mts",import.meta.url));
const entry=await emitModule("EditorLink.mts",source);
const panel=(await readFile(join(ide,"ai-panel.mjs"),"utf8"))
 .replace("  const home =", "  const mac = macAssistant();\n  const host = () => mac ? mac.host() : import(\"./sdk/deps/common-lib.js\");\n  const home = !!mac ||")
 .replace('      ? import("./sdk/deps/common-lib.js")','      ? host()')
 .replace('      const { clientPlugin, dock } = await import("./sdk/deps/common-lib.js");',
 `      if (mac) {
        say("Connecting to Local Home…");
        await mac.ensure(signal);
        if (!current()) return;
      }
      const { clientPlugin, dock } = await host();`)
 .replace('location.origin.startsWith("http://127.0.0.1:")', '!mac && location.origin.startsWith("http://127.0.0.1:")')
 .replace('if (home) {\n        if (!selectedModel())', 'if (home) {\n        if (mac) await mac.ensure(signal);\n        if (!current()) return;\n        if (!selectedModel())');
assert.equal(panel.match(/mac\.ensure/g)?.length,2);
assert.equal(panel.match(/import\("\.\/sdk\/deps\/common-lib\.js"\)/g)?.length,1);
await writeFile(join(desk,"ai-panel.mjs"),Buffer.concat([entry,Buffer.from("\n"+panel)]));
// The native panel and its fallback prompts use the same development
// guidance and practice tasks as the browser and CLI.
for (const file of ["ai-client.mjs","ai-core.mjs","ai-practice.mjs","prompt.mjs"])
  await copyFile(join(ide,file),join(desk,file));
// The native installer and the CLI share Files' stored-code hash function.
await copyFile(join(ide,"code-hash.mjs"),join(desk,"code-hash.mjs"));
// Retain the desktop SDK's existing tool set, add bounded recovery for
// malformed local replies with the same semantics as Home.
const workspace=await readFile(join(desk,"ai-workspace.mjs"),"utf8");
if (!workspace.includes("LocalToolError")) {
 const current=await readFile(join(ide,"ai-workspace.mjs"),"utf8");
 const match=/    const raw = await ask\([\s\S]*?    signal.throwIfAborted\(\);/;
 const code=current.slice(current.indexOf("    let raw;\n    try {\n      raw = await ask("),current.indexOf("    let a;\n    try {\n      a = raw.trimStart"));
 assert(code.includes("LocalToolError") && code.length<1200 && match.test(workspace));
 await writeFile(join(desk,"ai-workspace.mjs"),'import { LocalToolError } from "./ai-client.mjs";\n'+workspace
   .replace('  const limit = context.limit || 36;', '  const limit = context.limit || 36;\n  let corrections = 0;')
   .replace(match,code));
}
const css=await readFile(join(ide,"desk.css"),"utf8");
const marker="#ai-connect.a-primary-connect {";
const target=await readFile(join(desk,"desk.css"),"utf8");
assert(css.includes(marker));
if (!target.includes(marker)) await writeFile(join(desk,"desk.css"),target+"\n"+css.slice(css.indexOf(marker)));
