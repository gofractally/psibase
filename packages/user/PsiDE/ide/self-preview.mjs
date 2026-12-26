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
  if (app==="appstore") {
    // A srcdoc frame has an opaque URL. React keeps its own route state.
    history.pushState = history.replaceState = () => {};
  }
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

// Runs only in the opaque sandbox. App Store's real views and subscription
// lifecycle operate on local records, without a chain, client host or storage.
function demoStore() {
  const user = "demo";
  const state = { user, status: "live", service: "appstore", session: 1 };
  const cards = [
    ["git", "Git", "developer", "Track project history and compare revisions."],
    ["pside", "PsiDE", "developer", "Write and verify apps in your browser."],
    ["tickets", "Tickets", "social", "Create events, sell tickets and check guests in."],
    ["tokens", "Tokens", "money", "Keep track of your token balances."],
  ].map(([account, name, category, line]) => ({
    account, name, category, line, icon: "", banner: "", control: "", added: 10,
    preAdded: false, published: 1796947000, updated: 1796947200, reviews: 0, average: "",
  }));
  const mine = new Set(["pside"]);
  const reviews = new Map();
  const subscriptions = new Set();
  let block = 1;
  function page(account) {
    const card = cards.find(c => c.account === account);
    if (!card) return null;
    const rows = reviews.get(account) || [];
    return {
      card, developerName: "Sandbox", controlSays: "", about: "## " + card.name +
        "\n\n" + card.line + "\n\nThis preview keeps changes here until you rebuild.",
      shots: [], worksWith: [], source: "", terms: "Local example only.", mine: mine.has(account),
      rating: { reviews: rows.length, average: card.average,
        bars: [5,4,3,2,1].map(stars => rows.filter(row => row.stars === stars).length) },
      myReview: rows.find(row => row.account === user) || null,
    };
  }
  function answer(name, args) {
    if (name === "categories") return { categories: ["developer", "money", "social"] };
    if (name === "featured") return { featured: cards.slice(1,3) };
    if (name === "app") return { user, app: page(args.account) };
    if (name === "apps") {
      const filtered = cards.filter(c => (!args.category || c.category === args.category) &&
        c.name.toLowerCase().startsWith(args.search.toLowerCase()));
      return { apps: { edges: filtered.slice(0, args.first).map(node => ({ node })), hasNextPage: filtered.length > args.first } };
    }
    if (name === "reviews") {
      const rows = reviews.get(args.app) || [];
      return { reviews: { reviews: rows.slice(0, args.first), hasNextPage: rows.length > args.first } };
    }
    throw Error("Unknown preview query");
  }
  const query = name => ({
    request: args => ({name, args}),
    read: data => ({ kind: "data", data, errors: [] }),
  });
  const plugin = {
    state: () => state,
    onSession: () => () => {},
    onState: notify => { notify(state); return () => {}; },
    live({name, args}, onItem) {
      let last;
      const update = () => {
        if (!subscriptions.has(update)) return;
        const data = JSON.stringify(answer(name, args));
        if (last === data) return;
        last = data;
        onItem({answer: JSON.parse(data), pending: false, block, followed: true});
      };
      subscriptions.add(update);
      queueMicrotask(update);
      return () => subscriptions.delete(update);
    },
    async call(method, {account, stars, text}) {
      const card = cards.find(c => c.account === account);
      if (!card) throw Error("Unknown preview app.");
      let message;
      if (method === "add" || method === "remove") {
        const add = method === "add";
        if (mine.has(account) !== add) card.added += add ? 1 : -1;
        if (add) mine.add(account); else mine.delete(account);
        message = add ? "Added to the preview" : "Removed from the preview";
      } else if (method === "review" || method === "remove_review") {
        const rows = (reviews.get(account) || []).filter(row => row.account !== user);
        if (method === "review") {
          if (!mine.has(account) || !Number.isInteger(stars) || stars < 1 || stars > 5)
            throw Error("Add the app and select a rating.");
          rows.unshift({account:user, name:"Demo", stars, text, time:1796947200 + block});
        }
        reviews.set(account, rows);
        card.reviews = rows.length;
        card.average = rows.length ? (rows.reduce((n,r) => n+r.stars, 0) / rows.length).toFixed(1) : "";
        message = method === "review" ? "Preview review posted" : "Preview review removed";
      } else throw Error("Unavailable in preview.");
      ++block;
      for (const update of subscriptions) update();
      return message;
    },
  };
  function readDeveloper(_, account, revision) {
    const latest = "bafybei" + "a".repeat(52);
    const previous = "bafybei" + "b".repeat(51) + "a";
    const data = text => new TextEncoder().encode(text);
    const files = new Map([
      ["source/README.md", data("# " + page(account).card.name + "\n\nThis is a local example release.")],
      ["source/pside.json", data(JSON.stringify({name: account}))],
      ["source/ui/main.tsx", data('export const version = ' + (revision === previous ? 1 : 2) + ';')],
    ]);
    return {cid:revision || latest,latest,files,history:[{version:previous,label:"Previous preview",source:"publisher"}]};
  }
  return {plugin,query,readDeveloper};
}

// The production bundle inlines CommonApi. Recompile a copy with explicit
// in-memory adapters instead of rewriting the emitted JavaScript or loading
// an untrusted plugin. No code from the project runs in this worker.
async function bundleStore(source, schemas) {
  const {buildAppStoreUI} = await import("./appstore-web.mjs");
  const project = new Map(source);
  const put = (path, text) => project.set("ui/" + path, utf8.encode(text));
  const use = (path, change) => put(path, change(decode.decode(project.get("ui/" + path))));
  put("src/sandbox.ts", "const demo=(" + demoStore.toString() + ")();" +
    "export const clientPlugin=()=>demo.plugin, readDeveloper=demo.readDeveloper;" +
    ["categories","featured","apps","app","reviews"].map(name =>
      'export const '+name+'Query=demo.query("'+name+'");').join(""));
  use("src/main.tsx", text => text.replace('"@psibase/common-lib"', '"./sandbox"'));
  use("src/app.tsx", text => text.replace(/"@\/generated\/\w+\.pql"/g, '"./sandbox"'));
  put("shared/components/theme-provider.tsx", "export const ThemeProvider=({children})=>children;");
  put("shared/components/account-menu/index.ts", 'export const AccountMenu=()=>"@demo";');
  put("shared/hooks/use-connect-account.ts", "export const useConnectAccount=()=>({mutate(){}});");
  put("reader/store-read.mjs", 'export {readDeveloper} from "../src/sandbox";');
  const compiled = await buildAppStoreUI(project, schemas);
  const code = compiled.get("site/app.js");
  if (code.length > limit) throw Error("UI preview is too large.");
  return { code: decode.decode(code), style: compiled.get("site/app.css") };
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
        if(name==="install.mjs"||name==="install.js")return "export async function installOffline(){return false;}";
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
  self.onmessage=async ({data:{app,account,modules,source,schemas}})=>{
    try {
      self.postMessage(app==="appstore" ? await bundleStore(source,schemas)
        : {code:await bundleUI(app,account,modules)});
    }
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
  if (app==="github" && assets.has("icon.svg")) {
    // React sets the image's src after mount, outside the HTML below.
    const url = icon("icon.svg");
    code = code.replace(/(["'])\.\/icon\.svg\1/g, () => JSON.stringify(url));
  }
  const html = raw.replace(/<!doctype html>/i,"")
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi,"")
    .replace(/<meta\b[^>]*name=["']pside-host["'][^>]*>/gi,"")
    .replace(/href=(["'])(?:\.?\/)?([\w-]+\.css)\1/g,(_,q,name)=>'href="'+style(name)+'"')
    .replace(/(src|href)=(["'])(?:\.\/)?([\w-]+\.svg)\2/g,(_,attr,q,name)=>attr+'="'+icon(name)+'"');
  return head+'<script src="'+script(start)+'"></script>'+html+
    '<script type="module" src="'+script(code)+'"></script>';
}

// Only pass root UI modules to the bundler. A hosted SDK or client plugin
// may contain hundreds of megabytes and must never enter the preview.
export function selfPreview(frame, result, app, b64, error, project) {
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
  const source = new Map(), schemas = new Map();
  if (app==="appstore") {
    for (const [path,data] of (project || result.files)) {
      const name = project ? path : path.replace(/^source\//,"");
      if (!name.startsWith("ui/")) continue;
      bytes+=data.length;
      if (bytes>limit) throw Error("UI preview exceeds 8 MiB.");
      source.set(name,data);
    }
    for (const key of ["schema/live.bin","schema/live.graphql"]) {
      const data=result.files.get(key);
      if (!(data instanceof Uint8Array)) throw Error("Missing App Store preview schema.");
      bytes+=data.length;
      if (bytes>limit) throw Error("UI preview exceeds 8 MiB.");
      schemas.set(key,data);
    }
  }
  const worker=new Worker(new URL("./self-preview.mjs",import.meta.url),{type:"module"});
  const stop=()=>{clearTimeout(timer);worker.terminate();};
  const fail=message=>{stop();error(message);};
  const timer=setTimeout(()=>fail("Preview bundling timed out."),45000);
  worker.onmessage=({data})=>{
    stop();
    if(data.error)return error(data.error);
    if(data.style)assets.set("app.css",data.style);
    try{frame.srcdoc=documentFor(app,assets,data.code,b64);}
    catch(e){error(e.message);}
  };
  worker.onerror=()=>fail("Preview worker stopped.");
  worker.postMessage(app==="appstore" ? {app,source,schemas} : {app,account:result.account,modules:assets});
  return stop;
}
