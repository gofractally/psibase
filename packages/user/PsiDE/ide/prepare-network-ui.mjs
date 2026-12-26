// Maintainer only. Make the wallet SDK from the pinned Yarn workspace.
// No project code is executed. Only listed third-party libraries enter this bundle.
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import fs from "node:fs";
import { resolve, join, dirname } from "node:path";
const root=resolve(process.argv[2]);
const destination=join(dirname(fileURLToPath(import.meta.url)),"sdk/network-ui");
const req=createRequire(join(root,"package.json"));
const pnp=req(join(root,".pnp.cjs"));
if (!process.versions.pnp) pnp.setup();
const esbuild=createRequire(req.resolve("vite"))("esbuild");
const ts=req("typescript");
const read=path=>fs.readFileSync(path,"utf8");
const icons = new Set();
for (const path of ["packages/user/Tokens/ui/src","packages/shared-ui"]) {
 const dir=join(root,path);
 for (const file of fs.readdirSync(dir,{recursive:true}).sort()) {
  if(!/\.tsx?$/.test(file)||/\.test\./.test(file)) continue;
  const parsed=ts.createSourceFile(file,read(join(dir,file)),ts.ScriptTarget.Latest);
  for(const item of parsed.statements) {
   if(!ts.isImportDeclaration(item)||item.moduleSpecifier.text!=="lucide-react"||item.importClause?.isTypeOnly) continue;
   const imports=item.importClause.namedBindings;
   if(imports && ts.isNamedImports(imports)) for(const spec of imports.elements){
    const symbol=(spec.propertyName??spec.name).text;
    if(!spec.isTypeOnly && !["LucideIcon","LucideProps"].includes(symbol)) icons.add(symbol);
   }
  }
 }
}
const defaults = ["dayjs","dayjs/plugin/localizedFormat"];
const entries = new Map([
 ...defaults.map(id=>[id,"default"]),
 ["@dicebear/collection","glass,identicon"],["@dicebear/core","createAvatar"],
 ["lucide-react",[...icons].sort().join(",")],["radix-ui","AlertDialog,Slot"],
 ...["checkbox","dialog","dropdown-menu","label","popover","select","switch"].map(n=>["@radix-ui/react-"+n,"*"]),
 ...["@tanstack/react-query","class-variance-authority","clsx","next-themes","react-router-dom","sonner","tailwind-merge","usehooks-ts","zod"].map(id=>[id,"*"])
]);
const aliases={},modules={},licenses=new Map();
const options={
 absWorkingDir:root, target:"es2022",platform:"browser",format:"esm",bundle:true,write:false,
 metafile:true,minify:true,legalComments:"inline",define:{"process.env.NODE_ENV":'"production"'},
};
function collect(build) {
 for(const name of Object.keys(build.metafile.inputs)) {
   if (name.startsWith("dep:")||name.startsWith("bridge:")||name.startsWith("<"))continue;
   const loc=pnp.findPackageLocator(resolve(root,name));
   if(!loc) throw Error("Unknown dependency "+name);
   const {packageLocation:dir}=pnp.getPackageInformation(loc);
   const pkg=JSON.parse(read(join(dir,"package.json")));
   if(pkg.private || !pkg.name) continue;
   const id=pkg.name+"@"+pkg.version;
   if(licenses.has(id))continue;
   const texts=fs.readdirSync(dir).filter(f=>/^(licen[cs]e|copying|notice)([.-].*)?$/i.test(f)).sort().map(f=>read(join(dir,f)));
   licenses.set(id,[id,...(texts.length?texts:[String(pkg.license)])].join("\n"));
 }
}
for (const id of entries.keys()) aliases[id]=id.replace(/[@/]/g,"_")+".js";
const build=await esbuild.build({
 ...options,outdir:destination,splitting:true,chunkNames:"chunk-[hash]",
 entryPoints:Object.fromEntries([...entries.keys()].map(id=>[aliases[id].slice(0,-3),"dep:"+id])),
 plugins:[{name:"deps",setup(builder){
   builder.onResolve({filter:/^dep:/},arg=>({path:arg.path.slice(4),namespace:"dep"}));
   builder.onLoad({filter:/.*/,namespace:"dep"},({path})=>({
     contents:"export "+(entries.get(path) === "*" ? "*" : "{"+entries.get(path)+"}")+" from "+JSON.stringify(path)+";",
     loader:"js",resolveDir:root,
   }));
   // CommonJS dependencies require React too. Namespace wrapping keeps the
   // existing SDK React as the single instance even across CJS boundaries.
   builder.onResolve({filter:/^react(?:-dom)?(?:\/client|\/jsx-runtime)?$/},arg=>
      arg.kind==="require-call"?{path:arg.path,namespace:"bridge"}:{path:arg.path,external:true});
   builder.onLoad({filter:/.*/,namespace:"bridge"},({path})=>({
      contents:'export * from "' +path+ '"; export {default} from "' +path+ '";',loader:"js",resolveDir:root,
   }));
 }}],
});
collect(build);
for(const file of build.outputFiles) {
 if(file.text.includes(root)||file.text.includes("/.caches/yarn/"))throw Error("Embedded local build path");
 modules[file.path.split("/").pop()]=file.text;
}
const twBase=read(req.resolve("tailwindcss/index.css"));
const animateRoot=pnp.resolveToUnqualified("tw-animate-css",join(root,"package.json"));
const animate=read(join(animateRoot,"dist/tw-animate.css"));
const styles=await esbuild.build({...options,stdin:{resolveDir:root,contents:`
 import {compile} from "tailwindcss";
 import forms from "@tailwindcss/forms";
 const styles=new Map([["tailwindcss",${JSON.stringify(twBase)}],["tw-animate-css",${JSON.stringify(animate)}]]);
 export async function css(source, candidates) {
   const compiler=await compile(source,{
     loadStylesheet:async id=>{
       if (!styles.has(id))throw Error("Unsupported CSS import "+id);
       return {base:"",path:id,content:styles.get(id)};
     },
     loadModule:async id=>{
       if (id !== "@tailwindcss/forms")throw Error("Unsupported CSS plugin "+id);
       return {base:"",path:id,module:forms};
     },
   });
   return compiler.build(candidates);
 }` }});
collect(styles);
fs.mkdirSync(destination,{recursive:true});
const notices=[...licenses.keys()].sort().map(k=>licenses.get(k)).join("\n\n");
fs.writeFileSync(join(destination,"deps.json"),JSON.stringify({aliases,modules,notices}));
fs.writeFileSync(join(destination,"style.mjs"),styles.outputFiles[0].contents);
console.log("SDK modules",Object.keys(modules).length,"dependencies",licenses.size);
