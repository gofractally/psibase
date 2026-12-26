// Bundle both the reviewed SDK for ordinary apps and the desktop's additional
// network package profiles. The trusted build inputs come from PREPARED_IDE,
// never from the app being verified. Keep the original profile bytes intact.
import assert from "node:assert/strict";
import {cp, mkdir, readFile, writeFile} from "node:fs/promises";
import {join, resolve} from "node:path";
import {pathToFileURL} from "node:url";

const [ide, desk] = process.argv.slice(2).map(p=>resolve(p));
const sdk = join(desk, "sdk"), current = join(sdk, "current");
const text = path => readFile(path, "utf8");
const {siteSources} = await import(pathToFileURL(join(ide,"site-sources.mjs")));
const {checkSDK} = await import(pathToFileURL(join(ide,"provenance.mjs")));
const {localInput} = await import(pathToFileURL(join(ide,"project.mjs")));
const previous = [];
for (const profile of ["web","cpp","rust","cargo","self"]) {
  const manifest = {web:{},cpp:{cpp:{}},rust:{rust:{}},cargo:{cargo:{}},self:{selfHost:{}}}[profile];
  const lock = join("sdk",profile+".lock");
  const data = await localInput(lock);
  await checkSDK(new Map([["pside.lock",data],["pside.json",Buffer.from(JSON.stringify(manifest))]]));
  if(profile!=="self") previous.push(JSON.parse(await text(join(desk,lock))).sdk);
}
await mkdir(current);
for(const item of [...siteSources,"sdk","templates","examples"]) {
  await cp(join(ide,item),join(current,item),{recursive:true, errorOnExist:true, force:false});
}
// Keep the desktop-only examples. Use the current SDK for new projects.
await cp(join(ide,"templates"),join(desk,"templates"),{recursive:true});
const catalog = await text(join(desk,"examples/index.json"));
const updated = JSON.parse(await text(join(ide,"examples/index.json")));
const merged = new Map(JSON.parse(catalog).map(e=>[e.folder,e]));
for(const entry of updated) {
  merged.set(entry.folder,entry);
  await cp(join(ide,"examples",entry.folder),join(desk,"examples",entry.folder),{recursive:true});
}
await writeFile(join(desk,"examples/index.json"), JSON.stringify([...merged.values()],null,2)+"\n");
await writeFile(join(sdk,"toolchains.mjs"),(await text(new URL("toolchains.mjs",import.meta.url)))
  .replace("/* BUNDLED_HASHES */",JSON.stringify(previous)));
async function edit(filename, changes) {
  let body = await text(filename);
  for(const [from,to] of changes) {
    assert(body.includes(from), "Unrecognized desktop source in "+filename+": "+from);
    body = body.replaceAll(from,to);
  }
  await writeFile(filename,body);
}
const dispatch = ['./extended-pinned.mjs','./sdk/toolchains.mjs'];
for(const file of ["desk.mjs","pside.mjs"]) await edit(join(desk,file),[dispatch,
  ['"sdk/" + profile(files) + ".lock"', '(await import("./sdk/toolchains.mjs")).lockFile(files)']]);
await edit(join(desk,"worker.mjs"),[dispatch,
  ...["live.mjs","sdk/test-chain.mjs","debug-session.mjs","preview-build.mjs","test-funding.mjs"]
    .map(name=>['"./'+name+'"','"./sdk/current/'+name+'"'])]);
const host = join(desk,"../../host");
await edit(join(host,"prepare.mjs"),[
  ['import { profile } from "../lib/PsiDE/extended-pinned.mjs"',
   'import { profile, lockFile } from "../lib/PsiDE/sdk/toolchains.mjs"'],
  ['join(prefix, "lib/PsiDE/sdk", kind + ".lock")','join(prefix, "lib/PsiDE", lockFile(files))']]);
