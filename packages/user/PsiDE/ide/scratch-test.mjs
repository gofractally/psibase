import {build} from './engine.mjs';
import {readFile,readdir} from 'node:fs/promises';
for(const n of process.argv.slice(2)){
const folder='examples/'+n+'/';
const map=new Map();
for(const f of await readdir(folder,{recursive:true,withFileTypes:true}))if(f.isFile())map.set(f.parentPath.replace(/\\/g,'/').slice(folder.length)+'/'+f.name, new Uint8Array(await readFile(f.parentPath+'/'+f.name)));
const clean=new Map([...map].map(([k,v])=>[k.replace(/^\//,''),v]));
const r=await build(clean,console.log);console.log(r.modules,r.queries,r.files.get('site/app.js').length)
}
