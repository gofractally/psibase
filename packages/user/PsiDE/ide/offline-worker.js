// BUILD is provided by offline-prepare.mjs. This worker's scope covers only a
// private, disconnected route. Ordinary Home, account and app loads bypass it.
const base = "/__pside_offline__/";
const storage = "pside-static-v1";
const key = hash => "/__pside_asset__/" + hash;
const index = new Map(BUILD.files.map(row => [base+row[0],row]));
const home = new URL(self.location.origin);
home.hostname = home.hostname.replace(/^pside\./,"home.");
const policy = "default-src 'none'; script-src 'self' data: 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'; style-src 'self' data: 'unsafe-inline'; img-src 'self' data:; frame-src 'self'; frame-ancestors " + home.origin + "; base-uri 'none'; form-action 'none'; object-src 'none'";
const types = { mjs:"text/javascript", js:"text/javascript", css:"text/css", svg:"image/svg+xml", wasm:"application/wasm", png:"image/png", jpg:"image/jpeg", json:"application/json" };
function reply(body,type,status=200){
  return new Response(body,{status,headers:{
    "Content-Type":type, "X-Content-Type-Options":"nosniff",
    "Cache-Control":"no-store", "Content-Security-Policy":policy,
    "Cross-Origin-Resource-Policy":"same-origin", "Referrer-Policy":"no-referrer",
  }});
}
async function load(row,cache){
  const [path,hash,size] = row;
  const response = await fetch("/"+path,{cache:"no-store",mode:"same-origin",redirect:"error"});
  if (!response.ok) throw Error("Could not download " + path);
  const bytes = await response.arrayBuffer();
  const actual = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",bytes)),n=>n.toString(16).padStart(2,"0")).join("");
  if(bytes.byteLength!==size || actual!==hash) throw Error("This release changed. Reload PsiDE to update it.");
  // Never retain response cookies, auth challenges or personalized headers.
  await cache.put(key(hash),new Response(bytes));
}
async function inventory(cache){
  return new Set((await cache.keys()).map(request=>new URL(request.url).pathname));
}
const groups = {
  web:["web"], cpp:["cpp"], rust:["rust","cargo"], both:["cpp","rust","cargo"],
};
function available(group) {
  const includes = name => BUILD.files.some(row => row[3] === name);
  if(group==="both") return includes("cpp") && includes("rust");
  return Object.hasOwn(groups,group) && includes(group);
}
function missing(parts,have){
  const want = new Map();
  for(const row of BUILD.files)
    if(parts.includes(row[3]) && !have.has(key(row[1]))) want.set(row[1],row);
  return [...want.values()];
}
const sizeOf = rows => rows.reduce((sum,row)=>sum+row[2],0);
async function keep(parts,progress){
  const cache = await caches.open(storage);
  const pending = missing(parts,await inventory(cache));
  const total = sizeOf(pending);
  let saved = 0;
  // Keep peak memory bounded for the large single-file Wasm compilers.
  const take = async()=>{
    while(pending.length){
      const row = pending.shift();
      await load(row,cache);
      saved += row[2];
      progress?.({saved,total});
    }
  };
  await Promise.all(Array.from({length:parts.includes("web")?4:1},take));
}
self.addEventListener("install",event=>{
  // A failed update leaves the complete older installation available. The
  // browser activates a newer build only once no offline editors are using it.
  event.waitUntil(keep(["web"]));
});
self.addEventListener("activate",event=>{
  event.waitUntil((async()=>{
    const used = new Set(BUILD.files.map(row=>key(row[1])));
    const cache = await caches.open(storage);
    for(const url of await inventory(cache)) if (!used.has(url)) await cache.delete(url);
  })());
});
let downloading = false;
self.addEventListener("message",event=>{
  const port = event.ports[0];
  if (!port || !event.source?.url || new URL(event.source.url).origin !== self.location.origin) return;
  const {op,group,version} = event.data || {};
  event.waitUntil((async()=>{
    try {
      if (version && version!==BUILD.version) throw Error("An update is waiting. Close other offline PsiDE windows, then reopen.");
      if(op==="save"){
        if (!available(group) || downloading || new URL(event.source.url).pathname.startsWith(base))
          throw Error("The download is unavailable right now.");
        downloading = true;
        try { await keep(groups[group], p=>port.postMessage({progress:p})); }
        finally { downloading = false; }
      } else if(op!=="status") return;
      const have = await inventory(await caches.open(storage));
      const needed = {};
      for(const [name,parts] of Object.entries(groups)){
        if(!available(name)) continue;
        needed[name] = sizeOf(missing(parts,have));
      }
      port.postMessage({needed});
    } catch(error){
      port.postMessage({error:error?.name==="QuotaExceededError"?"Not enough browser storage. Free some space and try again.":error?.message || "Download interrupted."});
    } finally {port.close();}
  })());
});

async function offline(request) {
  const url = new URL(request.url);
  if(request.method!=="GET" || url.origin!==self.location.origin || url.search) return Response.error();
  if(request.mode==="navigate")
    return url.pathname===base ? reply(BUILD.html,"text/html; charset=utf-8") : Response.error();
  if(url.pathname===base+"target.json" || url.pathname==="/ai/session") return reply("null","application/json");
  const row = index.get(url.pathname);
  if(!row) return Response.error();
  const stored = await (await caches.open(storage)).match(key(row[1]));
  if(!stored) return reply("Open PsiDE online and save the required tools for offline use.","text/plain",503);
  // A new response has no online URL. All relative imports, including those
  // of nested module workers, therefore stay in the offline route.
  return reply(stored.body, types[row[0].split(".").pop()] || "application/octet-stream");
}
self.addEventListener("fetch",event=>event.respondWith(offline(event.request)));
