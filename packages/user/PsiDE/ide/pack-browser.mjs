// Optional SDK maintenance utility. Emit one offline document that needs no
// server, local executable or network. The Home edition loads regular ESM.
import { createRequire } from "node:module";
import { gzipSync } from "node:zlib";
import { readFile, writeFile } from "node:fs/promises";
import { join, resolve, basename } from "node:path";
import { readTree, home } from "./host.mjs";
const repo = resolve(process.argv[2] || "../psibase");
const req = createRequire(join(repo, "packages/user/Tickets/ui/package.json"));
if (!process.versions.pnp) req(join(repo, ".pnp.cjs")).setup();
const esbuild = createRequire(req.resolve("vite"))("esbuild");
const read = (name) => readFile(join(home, name), "utf8");
const assets = new Map();
for (const dir of ["sdk", "templates", "examples"]) {
  for (const [name, data] of await readTree(join(home, dir)))
    assets.set(dir + "/" + name, data);
}
for (const name of [
  "cpp.mjs",
  "rust.mjs",
  "engine.mjs",
  "layout.mjs",
  "cargo.mjs",
  "compiler-cache.mjs",
  "compiler-store.mjs",
  "annotations.mjs",
  "schema-docs.mjs",
  "service-api.mjs",
  "cpp-service.mjs",
  "interface-project.mjs",
  "interface-compat.mjs",
  "interface-bindings.mjs",
  "project-libraries.mjs",
  "native-profile.mjs",
  "cargo-driver.mjs",
  "cargo-opt.mjs",
  "cargo-schema.mjs",
  "macro-host.mjs",
  "schema.mjs",
  "verify.mjs",
])
  assets.set(name, await readFile(join(home, name)));
async function script(name) {
  const result = await esbuild.build({
    entryPoints: [join(home, name)],
    bundle: true,
    write: false,
    platform: "browser",
    format: "esm",
    // The offline worker is a classic Blob worker. Shared AI tooling
    // contains an import.meta URL in its separate hosted worker launcher.
    define: name === "worker.mjs" ? { "import.meta.url": "self.location.href" } : {},
    target: "es2022",
    legalComments: "inline",
    external: ["node:*", "./sdk/deps/common-lib.js"],
    plugins: [
      {
        name: "embedded",
        setup(build) {
          build.onLoad(
            { filter: /\/(desk|input|project|rust|schema)\.mjs$/ },
            async (args) => {
              const file = basename(args.path);
              let contents = await readFile(args.path, "utf8");
              if (file === "schema.mjs")
                contents = contents.split("export async function schemaCli")[0];
              if (file === "input.mjs")
                contents =
                  'export const bytes=name=>globalThis.readPsiAsset("sdk/"+(name.startsWith("./")?name.slice(2):name))';
              if (file === "project.mjs")
                contents = contents.replace(
                  /export async function localInput[\s\S]*?export async function createProject/,
                  "export const localInput=name=>globalThis.readPsiAsset(safePath(name));\nexport async function createProject",
                );
              if (file === "rust.mjs")
                contents = contents.replace(
                  /const sdk = new URL[\s\S]*?let cached;/,
                  'const target="wasm32-wasip1";const load=name=>globalThis.readPsiAsset("sdk/rust/"+name);let cached;',
                );
              if (file === "desk.mjs") {
                contents = contents
                  .replace(
                    /new Worker\(new URL\("\.\/worker.mjs", import.meta.url\), \{[\s\S]*?\}\)/,
                    "globalThis.startPsiWorker()",
                  )
                  .replaceAll("await fetch(", "await globalThis.psiFetch(");
                if (!contents.includes("globalThis.startPsiWorker()"))
                  throw Error("Update the offline worker adapter.");
              }
              return { contents, loader: "js" };
            },
          );
        },
      },
    ],
  });
  return result.outputFiles[0].text;
}
const worker =
  `
let nextRead=0;
globalThis.readPsiAsset=path=>new Promise((resolve,reject)=>{
  const read=++nextRead;
  const receive=e=>{
    if(e.data?.reply!==read)return;
    e.stopImmediatePropagation();
    removeEventListener('message',receive);
    if(e.data.error)reject(Error(e.data.error));else resolve(e.data.data);
  };
  addEventListener('message',receive,{capture:true});
  postMessage({read,path});
});
` + (await script("worker.mjs"));
const desk = await script("desk.mjs");
assets.set("worker.bundle", Buffer.from(worker));
assets.set("desk.bundle", Buffer.from(desk));
let html = (await read("index.html"))
  .replace('<link rel="icon" href="mark.svg" />', "")
  .replace(
    'href="desk.css"',
    'href="data:text/css;base64,' +
      Buffer.from(await read("desk.css")).toString("base64") +
      '"',
  )
  .replace(
    'href="dependencies.css"',
    'href="data:text/css;base64,' +
      Buffer.from(await read("dependencies.css")).toString("base64") +
      '"',
  )
  .replace(
    'href="pass.css"',
    'href="data:text/css;base64,' +
      Buffer.from(await read("pass.css")).toString("base64") +
      '"',
  )
  .replace(
    'src="mark.svg"',
    'src="data:image/svg+xml;base64,' +
      Buffer.from(await read("mark.svg")).toString("base64") +
      '"',
  );
html = html.slice(0, html.indexOf('<script src="sdk/jszip.js"'));
const index = new Map();
const packed = [];
for (const [path, data] of assets) {
  const i = index.size;
  index.set(path, i);
  packed.push(
    '<script type="application/octet-stream" id="item-' +
      i +
      '">' +
      gzipSync(data, { level: 5 }).toString("base64") +
      "</script>",
  );
}
html +=
  packed.join("\n") +
  "<script type=module>\nconst index=new Map(" +
  JSON.stringify([...index]) +
  ");\n" +
  `
globalThis.readPsiAsset=async path=>{
 const item=document.getElementById('item-'+index.get(path));
 if(!item)throw Error('This local edition does not include '+path);
 const encoded=item.textContent;
 const parts=[];
 for(let i=0;i<encoded.length;i+=131072){
   const decoded=atob(encoded.slice(i,i+131072)),part=new Uint8Array(decoded.length);
   for(let j=0;j<part.length;j++)part[j]=decoded.charCodeAt(j);
   parts.push(part);
 }
 const stream=new Blob(parts).stream().pipeThrough(new DecompressionStream('gzip'));
 return new Uint8Array(await new Response(stream).arrayBuffer());
};
globalThis.psiFetch=async path=>{
 if(path==='./target.json')return Response.json(null);
 if(!path.startsWith('./examples/'))throw Error('This local copy only creates local files.');
 return new Response(await readPsiAsset(path.slice(2)));
};
const blobModule=async name=>URL.createObjectURL(new Blob([await readPsiAsset(name)],{type:'text/javascript'}));
try{
 const worker=await blobModule('worker.bundle');
 globalThis.startPsiWorker=()=>{
   const w=new Worker(worker);
   w.addEventListener('message',async e=>{
     if(!e.data?.read)return;
     e.stopImmediatePropagation();
     const {read,path}=e.data;
     try{
      const data=await readPsiAsset(path);
      w.postMessage({reply:read,data},[data.buffer]);
     }catch(err){w.postMessage({reply:read,error:err.message})}
   });
   return w;
 };
 const script=document.createElement('script');
 script.src=await blobModule('sdk/jszip.js');
 const ready=new Promise((ok,fail)=>{script.onload=ok;script.onerror=fail});
 document.body.append(script);await ready;
 await import(await blobModule('desk.bundle'));
}catch(e){document.getElementById('log').textContent='Unable to load the local editor. '+e.message}
</script></body></html>`;
await writeFile(resolve(process.argv[3] || "PsiDE.html"), html);
console.log("Standalone HTML", html.length);
