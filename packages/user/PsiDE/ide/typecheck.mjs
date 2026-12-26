// The editor, agents, browser build worker and clpsi all consume the same
// in-memory project. No tsconfig, plugins, filesystem access or module loading
// from the project. Only SDK code can run in the language worker.
import { localInput } from "./project.mjs";
import { safePath } from "./files.mjs";
import { interfaceModules } from "./typed-interfaces.mjs";

const decode = bytes => new TextDecoder("utf-8", {fatal:true}).decode(bytes);
let sdk;
async function compiler() {
  return sdk ??= Promise.all([
    import("./sdk/typecheck/compiler.mjs").then(m=>m.default),
    localInput("sdk/typecheck/declarations.json").then(b=>Object.entries(JSON.parse(decode(b)))),
  ]).catch(error=>{sdk=undefined;throw Error("Missing TypeScript SDK. "+error.message);});
}

export async function emitModule(path,bytes) {
  const [ts]=await compiler();
  const output=ts.transpileModule(decode(bytes),{fileName:path,reportDiagnostics:true,
    compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ESNext,
      moduleResolution:ts.ModuleResolutionKind.Bundler,jsx:ts.JsxEmit.ReactJSX,
      newLine:ts.NewLineKind.LineFeed,sourceMap:false,isolatedModules:true}});
  const issue=output.diagnostics?.find(d=>d.category===ts.DiagnosticCategory.Error);
  if(issue)throw Error(path+" TS"+issue.code+" "+ts.flattenDiagnosticMessageText(issue.messageText,"\n"));
  return new TextEncoder().encode(output.outputText);
}

const base="/project/";
const projectPath=p=>base+safePath(p);
const relative=p=>p.startsWith(base)?p.slice(base.length):p;
const kit=p=>/^(?:ui\/)?(?:examples|templates)\//.test(p);
const declaration=p=>/\.d\.[cm]?ts$/.test(p);

async function environment(project,artifacts,build) {
  let source=new Map(project);
  const manifest=JSON.parse(decode(source.get("pside.json")));
  const app=manifest.selfHost?.app;
  const [ts,declarations]=await compiler();
  if(ts.sys)throw Error("Expected a browser-only TypeScript compiler.");
  const data=new Map(declarations), roots=[], paths={};
  if(app==="appstore"){
    const {prepareAppStoreTypes,appStoreDeclarations}=await import("./appstore-types.mjs");
    source=await prepareAppStoreTypes(source,artifacts,build);
    for(const [name,text] of await appStoreDeclarations())data.set(name,text);
    paths["@/*"]=["/project/ui/src/*"];
    paths["/common/common-lib.js"]=["/node_modules/@psibase/common-lib/index.d.ts"];
    paths["@shared/*"]=["/project/ui/shared/*"];
  } else if(manifest.queries) {
    const required=[manifest.schema,manifest.sdl].filter(Boolean);
    if(required.some(p=>!source.has(p)&&!artifacts?.has(p))&&build) artifacts=(await build()).files;
    for(const path of required)if(artifacts?.has(path))source.set(path,artifacts.get(path));
    if(required.every(p=>source.has(p))){
      const {prepareQueries}=await import("./engine.mjs");
      await prepareQueries(source,manifest);
    }
  }
  const modules=await interfaceModules(source,artifacts,app);
  for(const [name,code] of modules){
    const path="/interfaces/"+name+"/index.d.ts";
    data.set(path,code);
    paths["@psibase/"+name]=[path];
  }
  for(const path of [...source.keys()].sort()){
    if(!/\.(?:[cm]?ts|tsx|m?js|json)$/.test(path)||/(?:^|\/)node_modules\//.test(path))continue;
    if(app==="pside"&&kit(path))continue; // independent projects with their own manifests
    const name=projectPath(path);
    data.set(name,decode(source.get(path)));
    if(/\.(?:[cm]?ts|tsx)$/.test(path))roots.push(name);
  }
  if(manifest.typescript==="strict"&&!roots.includes(projectPath(manifest.entry)))
    throw Error("The entry point is outside the strict TypeScript project.");
  const count=roots.filter(p=>!declaration(p)).length;
  if(manifest.cpp||manifest.rust){
    roots.push("/lib/pside-wasm.d.ts");
    data.set(roots.at(-1),'declare module "pside:wasm" { const wasm: Record<string,(...args:number[])=>number>; export default wasm; }');
  }
  const options={
    target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ESNext,moduleResolution:ts.ModuleResolutionKind.Bundler,
    jsx:ts.JsxEmit.ReactJSX,strict:true,noEmit:true,skipLibCheck:true,allowJs:true,checkJs:false,
    resolveJsonModule:true,allowImportingTsExtensions:true,esModuleInterop:true,types:[],paths,
  };
  const settings={
    getDefaultLibFileName:()=>"/lib/lib.es2022.full.d.ts",getCurrentDirectory:()=>"/project",
    getDirectories:()=>[],getCanonicalFileName:p=>p,useCaseSensitiveFileNames:()=>true,getNewLine:()=>"\n",
    fileExists:p=>data.has(p),readFile:p=>data.get(p),
    writeFile:()=>{throw Error("TypeScript emit is disabled.");},
  };
  return {ts,data,roots,options,settings,count,modules};
}

function position(file,start) {
  const {line,character}=file.getLineAndCharacterOfPosition(start);
  return {path:relative(file.fileName),offset:start,line:line+1,column:character+1};
}
function diagnostic(ts,d) {
  const item=d.file?position(d.file,d.start??0):{path:"",offset:0,line:1,column:1};
  return {...item,length:d.length??0,kind:"error",text:"TS"+d.code+" "+ts.flattenDiagnosticMessageText(d.messageText," ").slice(0,700)};
}

export async function checkTypes(project,artifacts,build) {
  const {ts,data,roots,options,settings,count:checked,modules}=await environment(project,artifacts,build);
  if(!checked)return {ok:false,checked,count:0,message:"No TypeScript files to check."};
  const program=ts.createProgram(roots,options,{...settings,
    getSourceFile:(name,version)=>data.has(name)?ts.createSourceFile(name,data.get(name),version):undefined});
  const diagnostics=ts.getPreEmitDiagnostics(program);
  const count=diagnostics.length,version=ts.version;
  const items=diagnostics.slice(0,64).map(d=>diagnostic(ts,d));
  const message=["TypeScript "+version+" · "+checked+" files · "+count+" diagnostics",
    ...items.map(d=>(d.path?d.path+":"+d.line+":"+d.column+" ":"")+d.text)].join("\n").slice(0,12000);
  return {ok:!count,checked,count,version,strict:true,interfaces:[...modules.keys()],items,message};
}

// Incremental snapshots are private to the worker and die with the project.
// An agent can request the same operations but receives edits as data only.
export async function languageSession(project,artifacts,build) {
  const {ts,data,roots,options,settings}=await environment(project,artifacts,build);
  let serial=0;
  const versions=new Map(),snapshots=new Map();
  const service=ts.createLanguageService({...settings,
    getCompilationSettings:()=>options,getScriptFileNames:()=>roots,
    getProjectVersion:()=>String(serial),getScriptVersion:p=>String(versions.get(p)??0),
    getScriptSnapshot:p=>{
      if(!data.has(p))return undefined;
      if(!snapshots.has(p))snapshots.set(p,ts.ScriptSnapshot.fromString(data.get(p)));
      return snapshots.get(p);
    },
  });
  function update(path,text) {
    const key=projectPath(path);
    if(!project.has(path)||!data.has(key)||typeof text!=="string")throw Error("Unknown editor document "+path);
    if(data.get(key)===text)return;
    data.set(key,text);versions.set(key,++serial);snapshots.delete(key);
  }
  function query({kind,path,offset=0,newName}) {
    const key=projectPath(path);
    if(!project.has(path)||!data.has(key)||!Number.isSafeInteger(offset)||offset<0||offset>data.get(key).length)
      throw Error("Invalid source path or UTF-16 offset.");
    const program=service.getProgram(),file=program.getSourceFile(key);
    if(!file)throw Error("Open a TypeScript source file in the current project.");
    const span=(f,s)=>({...position(f,s.start),length:s.length});
    const display=ts.displayPartsToString;
    let items=[];
    switch(kind){
      case "diagnostics":
        items=[...service.getSyntacticDiagnostics(key),...service.getSemanticDiagnostics(key)].slice(0,300).map(d=>diagnostic(ts,d));
        break;
      case "hover":{
        const h=service.getQuickInfoAtPosition(key,offset);
        if(h)items.push({...span(file,h.textSpan),kind:h.kind,text:display(h.displayParts),detail:display(h.documentation)});
        break;
      }
      case "completions":{
        const list=service.getCompletionsAtPosition(key,offset,{includeCompletionsForModuleExports:false});
        const prefix=/[\w$]*$/.exec(file.text.slice(0,offset))[0];
        const fallback={start:offset-prefix.length,length:prefix.length};
        items=(list?.entries??[]).filter(e=>e.name.toLowerCase().startsWith(prefix.toLowerCase())).slice(0,160)
          .map(e=>({...span(file,e.replacementSpan??list.optionalReplacementSpan??fallback),
            kind:e.kind,text:e.name,insertText:e.insertText??e.name}));
        break;
      }
      case "rename":
      case "references":
      case "definition": {
        if(kind==="rename"){
          if(typeof newName!=="string"||!/^[A-Za-z_$][\w$]*$/.test(newName)||ts.stringToToken(newName)!==undefined)
            throw Error("Expected a new identifier.");
          const info=service.getRenameInfo(key,offset,{allowRenameOfImportPath:false});
          if(!info.canRename)throw Error(info.localizedErrorMessage);
        }
        const entries=kind==="definition"?service.getDefinitionAtPosition(key,offset):kind==="references"?
          service.getReferencesAtPosition(key,offset):service.findRenameLocations(key,offset,false,false,true);
        if((entries?.length??0)>1000)throw Error("Too many locations. Narrow the symbol.");
        for(const e of entries??[]){
          const target=program.getSourceFile(e.fileName);
          if(!target)continue;
          const name=relative(e.fileName);
          if(kind==="rename"&&(!project.has(name)||declaration(name)))throw Error("Cannot rename generated or library symbols.");
          const s=e.textSpan;
          items.push({...span(target,s),kind:e.kind??kind,text:kind==="rename"?
            (e.prefixText??"")+newName+(e.suffixText??""):target.text.slice(s.start,s.start+s.length),
            detail:target.text.split("\n")[target.getLineAndCharacterOfPosition(s.start).line]?.trim().slice(0,320)});
        }
        break;
      }
      default:throw Error("Unsupported language request.");
    }
    return {ok:true,items,message:items.length+" "+kind};
  }
  return {query,update};
}
