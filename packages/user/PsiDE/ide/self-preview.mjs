// The SDK bundles a *copy* of the UI in an isolated worker. No project-supplied
// plugin, config file, module or script is executed by the worker or editor.
// Only the opaque sandbox runs the resulting code. It has no Home message
// bridge, account, credentials, real repositories or access to app storage.
const decode = new TextDecoder("utf-8", { fatal: true });
const utf8 = new TextEncoder();
const limit = 8 * 1024 * 1024;

// This function becomes part of the frame. Each launch gets a new data set.
function simulation(role,service) {
  const state = {user:"demo",session:1,status:"live",service};
  const repos = new Map();
  const creators = new Set();
  const remote = new Map([["demo/project", {
    repo:"demo/project", write:false, grants:[{app:"pside",write:false}],
  }]]);
  function github(method,{repo,write,app,operation}) {
    switch (method) {
      case "settings": return {user:state.user,repos:[...remote.values()]};
      case "profile": return {state:"ready",profile:{login:"demo",name:"Demo user",bio:"Local preview. No GitHub account connected."}};
      case "browse": {
        const {op}=JSON.parse(operation);
        const reply=body=>({status:200,body:JSON.stringify(body)});
        if(op==="repositories")return reply([{full_name:"demo/project",default_branch:"main",private:true}]);
        if(op==="branches")return github("branches",{});
        if(op==="commit")return reply({message:"Start project",tree:{sha:"3".repeat(40)}});
        if(op==="tree")return reply({tree:[{path:"README.md",type:"blob",size:28,sha:"4".repeat(40)}]});
        if(op==="blob")return reply({encoding:"base64",content:btoa("# Project\n\nSandbox preview")});
        if(op==="history")return reply([{sha:"1".repeat(40),commit:{message:"Start project"}}]);
        throw Error("Unavailable in preview.");
      }
      case "branches": return {status:200,body:JSON.stringify(["main","feature"].map((name,i)=>({
        name,commit:{sha:String(i+1).repeat(40)},protected:i===0,
      })))};
      case "connect": remote.set(repo,{repo,write,grants:[]});return {ready:true};
      case "disconnect":remote.delete(repo);return {};
      case "revoke":{
        const item = remote.get(repo);
        item.grants = item.grants.filter(g => g.app !== app);
        return {};
      }
    }
    throw Error("Not available in this preview.");
  }
  function git({op,name,app,access,allow,oid,kind,data,offset,branch,expected}) {
    const current = repos.get(name);
    const permissions = () => ({creators:[...creators], requests:[]});
    switch(op) {
      case "list": return [...repos.keys()];
      case "permissions": return permissions();
      case "allowCreate":
        if (allow) creators.add(app); else creators.delete(app);
        return permissions();
      case "create":
        if (current || !/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}$/.test(name)) throw Error("Choose an unused repository name.");
        repos.set(name,{refs:Object.create(null),grants:Object.create(null),objects:new Map(),bytes:0});
        break;
      case "grant":
        if (access==="read" || access==="write") current.grants[app]=access;
        else delete current.grants[app];
        break;
      case "refs":break;
      case "has":return current.objects.has(oid);
      case "put":{
        const prefix=offset ? current.objects.get(oid).raw : "";
        const raw=prefix+atob(data);
        current.bytes+=raw.length-prefix.length;
        current.objects.set(oid,{raw,kind});
        return {oid};
      }
      case "get":{
        const item=current.objects.get(oid);
        return {kind:item.kind,size:item.raw.length,data:btoa(item.raw.slice(offset,offset+192*1024))};
      }
      case "advance":
        if((current.refs[branch]??null)!==expected)throw Error("Branch changed.");
        current.refs[branch]=oid;
        break;
      default: throw Error("Not available in this preview.");
    }
    const row=repos.get(name);
    return {name,write:true,refs:row.refs,bytes:row.bytes,grants:row.grants};
  }
  return {
    state:()=>state,
    onSession:()=>{},
    onState:fn=>queueMicrotask(()=>fn(state)),
    async callAs(user,method,args={}) {
      if(role==="github") return JSON.stringify(github(method,args));
      if(method==="repository") return JSON.stringify(git(JSON.parse(args.request)));
      throw Error("Account keys and Vault are unavailable in the sandbox.");
    },
  };
}

// In the nested IDE, show the actual editor with a disposable in-memory example.
// Storage, deployment, credentials and nested toolchains are intentionally absent.
function example() {
  const files = {
    "pside.json": JSON.stringify({entry:"app.js",name:"Preview"}),
    "app.js": 'document.querySelector("h1").textContent = "Hello, PsiDE!";',
    "index.html": '<h1></h1><script type="module" src="./app.js"></script>',
    "style.css": "h1 { color: seagreen; }",
  };
  const paths = Object.keys(files);
  const example = [{name:"Hello",folder:"demo",files:paths}];
  globalThis.fetch = async input => {
    const key = String(input).replace(/^\.\//,"");
    if(key==="examples/index.json") return Response.json(example);
    if(key.startsWith("examples/demo/")&&paths.includes(key.slice(14)))
      return new Response(files[key.slice(14)]);
    return new Response("",{status:404});
  };
}

function before(app) {
  document.addEventListener("click",event=>{
    if(event.target.closest("a"))event.preventDefault();
  },true);
  const disabled = app==="pside"
    ? ["new-project","build","deploy","save","open","chain","lab","ai-open","git","github-view","verify","offline-tools"]
    : app==="git" ? ["keys","local","pin","export"] : [];
  document.addEventListener("click",event=>{
    if(disabled.includes(event.target.closest("button")?.id)){
      event.preventDefault();event.stopImmediatePropagation();
    }
  },true);
  document.addEventListener("DOMContentLoaded",()=>{
    for(const id of disabled){
      const button=document.getElementById(id);
      if(button){
        button.disabled=true;button.title="Unavailable in the sandbox";
        new MutationObserver(()=>{if(!button.disabled)button.disabled=true;})
          .observe(button,{attributes:true,attributeFilter:["disabled"]});
      }
    }
  });
}

async function bundleUI(app,account,modules) {
  const { rollup } = await import("./sdk/rollup.mjs");
  const input=app==="pside"?"desk.mjs":"app.js";
  const common="/common/common-lib.js";
  const bundle=await rollup({
    input,
    plugins:[{
      name:"sandbox-ui",
      resolveDynamicImport(id){
        // SDK calls and optional third-party providers have no connection.
        if(id===common)return common;
        if(id==="./git.mjs" || id==="./vim.mjs" || (["./live-query.mjs","./react.mjs","./react-dom-client.mjs"].includes(id) && modules.has(id.slice(2))))return id.slice(2);
        return "unavailable";
      },
      resolveId(id){
        const name=id.replace(/^\.\//,"");

        if(name.startsWith("sdk/"))return "disabled-sdk";
        if(id===common || modules.has(name))return name;
        throw Error("Preview cannot load "+id.slice(0,100));
      },
      load(name){
        if(name===common)
          return "const plugin=("+simulation.toString()+")("+JSON.stringify(app)+","+JSON.stringify(account)+");export const clientPlugin=()=>plugin,dock={open(){}};";
        if(name==="disabled-sdk")return `
          const disabled=()=>{throw Error("The nested IDE has no access to an SDK.")};
          export {disabled as parse, disabled as compileQuery, disabled as loadSchema, disabled as readAnswer,
            disabled as accountNumber, disabled as accountName, disabled as createPql,
            disabled as bytes, disabled as PsszSchema, disabled as psszEvolvesFrom,
            disabled as psszEquivalent};`;
        if(name==="unavailable")return "export const unavailable=true;";
        if(name==="install.mjs")return "export async function installOffline(){return false;}";
        if(name==="self-preview.mjs")return "export function selfPreview(){}";
        const bytes=modules.get(name);
        if(!(bytes instanceof Uint8Array))throw Error("Missing preview module.");
        return decode.decode(bytes);
      },
    }],
    onwarn(w){if(w.code==="UNRESOLVED_IMPORT")throw Error(w.message);},
  });
  try {
    const {output}=await bundle.generate({format:"es",inlineDynamicImports:true});
    const code=output[0].code;
    if(code.length>limit)throw Error("UI preview is too large.");
    return code;
  } finally {await bundle.close();}
}
if(typeof WorkerGlobalScope!=="undefined" && self instanceof WorkerGlobalScope){
  self.onmessage=async ({data:{app,account,modules}})=>{
    try {self.postMessage({code:await bundleUI(app,account,modules)});}
    catch(error){self.postMessage({error:error.message});}
  };
}

function documentFor(app, assets, code, b64) {
  const script = source => "data:text/javascript;base64," + b64(utf8.encode(source));
  const style = name => "data:text/css;base64," + b64(assets.get(name) || new Uint8Array());
  const icon = name => "data:image/svg+xml;base64," + b64(assets.get(name) || new Uint8Array());
  const policy = "default-src 'none';script-src data:;style-src data: 'unsafe-inline';img-src data:;base-uri 'none';form-action 'none';connect-src 'none';frame-src 'none';worker-src 'none';object-src 'none'";
  const raw=decode.decode(assets.get("index.html"));
  const head = '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="'+policy+'"><meta name="referrer" content="no-referrer">';
  const start="("+before.toString()+")("+JSON.stringify(app)+");"+(app==="pside"?"("+example.toString()+")();":"");
  const html = raw.replace(/<!doctype html>/i,"")
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi,"")
    .replace(/<meta\b[^>]*name=["']pside-host["'][^>]*>/gi,"")
    .replace(/href=(["'])(?:\.\/)?([\w-]+\.css)\1/g,(_,q,name)=>'href="'+style(name)+'"')
    .replace(/(src|href)=(["'])(?:\.\/)?([\w-]+\.svg)\2/g,(_,attr,q,name)=>attr+'="'+icon(name)+'"');
  return head+'<script src="'+script(start)+'"></script>'+html+
    '<script type="module" src="'+script(code)+'"></script>';
}

// Only pass root UI modules to the bundler. A hosted SDK or client plugin
// may contain hundreds of megabytes and must never enter the preview.
export function selfPreview(frame, result, app, b64, error) {
  frame.setAttribute("sandbox","allow-scripts allow-forms");
  frame.referrerPolicy="no-referrer";
  frame.title="Sandboxed UI preview";
  const assets=new Map();
  let bytes=0;
  for(const [path,data] of result.files) {
    if(!/^site\/(?:[\w-]+\.(?:m?js|css|svg)|index\.html)$/.test(path))continue;
    bytes+=data.length;
    if(bytes>limit)throw Error("UI preview exceeds 8 MiB.");
    assets.set(path.slice(5),data);
  }
  if(!assets.has("icon.svg")&&result.files.has("appstore/img/icon.svg"))assets.set("icon.svg",result.files.get("appstore/img/icon.svg"));
  const worker=new Worker(new URL("./self-preview.mjs",import.meta.url),{type:"module"});
  const stop=()=>{clearTimeout(timer);worker.terminate();};
  const fail=message=>{stop();error(message);};
  const timer=setTimeout(()=>fail("Preview bundling timed out."),45000);
  worker.onmessage=({data})=>{
    stop();
    if(data.error)return error(data.error);
    try{frame.srcdoc=documentFor(app,assets,data.code,b64);}
    catch(e){error(e.message);}
  };
  worker.onerror=()=>fail("Preview worker stopped.");
  worker.postMessage({app,account:result.account,modules:assets});
  return stop;
}
