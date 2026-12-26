// Network packages replace boot services on the private TestUsers node.
// Only the shipped catalog can authorize accounts, hooks and dependencies.
// No project scripts, manifest flags, credentials or outside endpoints.
import { readFile, writeFile, rename, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import { isDeepStrictEqual as same } from "node:util";
import { get } from "node:http";
import { access } from "node:fs/promises";
import { materialize } from "./package-cache.mjs";
import { supplier } from "./source-packages.mjs";
import { createHash, randomUUID } from "node:crypto";
import { brotliCompressSync, brotliDecompressSync, constants } from "node:zlib";
import JSZip from "./zip.cjs";
import { readDocs } from "../lib/PsiDE/schema-docs.mjs";
import { listing } from "../lib/PsiDE/publish.mjs";
import { checkReleaseDependencies } from "../lib/PsiDE/interface-project.mjs";
import { extractSchemas } from "../lib/PsiDE/schema.mjs";
const requireThat = (ok,message) => { if(!ok) throw Error(message); };
const digest = b => createHash("sha256").update(b).digest("hex");
const json = b => JSON.parse(Buffer.from(b).toString("utf8"));
const read = async path => json(await readFile(path));
const wire = obj => Buffer.from(JSON.stringify(obj));
const policies = await read(new URL("./network-packages.json",import.meta.url));
const entry = name => "service/" + name.replace("+","/");
const file = (zip,path) => {
  const value = zip.file(path);
  requireThat(value,"Missing installed package file " + path);
  return value.async("nodebuffer");
};
// A package contains Wasm. SetCode identifies the stored bytes, which may
// differ even for identical modules (genesis, install, historical raw Wasm).
// Validate the stream the node actually used. Never re-encode it with zlib.
const maxModule = 15 * 1024 * 1024; // psibase_code::MAX_INFLATED_CODE
const maxStored = 16 * 1024 * 1024;
export async function matchStoredModules(gql, stored, candidates, decoded = new Map()) {
  // Compare a whole reviewed package at a time, never a mix of revisions.
  const names = Object.keys(stored);
  let possible = candidates.filter(m => m && Object.keys(m).length === names.length &&
    names.every(n => Object.hasOwn(m,n)));
  for (const name of names) {
    if (!possible.length) return false;
    const hash = stored[name];
    if (hash === null) {
      possible = possible.filter(m => m[name] === null);
      continue;
    }
    requireThat(typeof hash === "string" && /^[0-9a-f]{64}$/.test(hash), "Invalid stored code hash at @"+name);
    // The older node stored plain Wasm. If the digest already matches,
    // fetching a large uncompressed codeHex response is unnecessary.
    let moduleHash = possible.some(m => m[name] === hash) ? hash : decoded.get(hash);
    if (!moduleHash) {
      requireThat(/^[a-z][a-z0-9-]*(?:\+[0-9]+)?$/.test(name), "Invalid network service name");
      const {code} = await gql("setcode", '{code(account:"'+name+'"){codeHash codeHex}}');
      const hex = code?.codeHex;
      requireThat(code?.codeHash?.toLowerCase() === hash && typeof hex === "string" &&
        hex.length > 0 && hex.length <= 2*maxStored && hex.length % 2 === 0 &&
        /^[0-9a-fA-F]+$/.test(hex), "Invalid stored code at @"+name);
      const bytes = Buffer.from(hex,"hex");
      requireThat(digest(bytes) === hash, "Stored code digest mismatch at @"+name);
      // Older raw code that failed the digest comparison cannot be adopted.
      if (bytes.length >= 4 && bytes.readUInt32LE(0) === 0x6d736100) return false;
      let result;
      try {
        result = brotliDecompressSync(bytes, {info:true,maxOutputLength:maxModule});
      } catch {
        throw Error("Invalid or oversized Brotli service code at @"+name);
      }
      requireThat(result.engine.bytesWritten === bytes.length, "Trailing stored code at @"+name);
      moduleHash = digest(result.buffer);
      decoded.set(hash,moduleHash);
    }
    possible = possible.filter(m => m[name] === moduleHash);
  }
  return possible.length !== 0;
}

export async function packageNetwork({ prefix, files, recipe, cache }) {
  const project = json(files.get("source/pside.json"));
  const name = project.network?.name;
  const account = json(files.get("psibase.json")).account;
  const rule = Object.hasOwn(policies,name) && policies[name];
  requireThat(project.format==="network-v1" && rule && rule.account===account, "This network package is not enabled on the local chain.");
  const dir=join(prefix,"share/psibase/packages");
  const index=await read(join(dir,"index.json"));
  // Only archives already shipped with this node may own services.
  // A site can depend on a separate service package (e.g. a system app).
  async function trusted(label,source,services,accounts) {
    const item=index.find(row=>row.name===label);
    // First-time dev installations have reviewed package metadata and routing
    // in the kit. Neither the project nor a network response grants ownership.
    const initial=!item && rule.bootstrap && label===name ? rule.bootstrap : null;
    let zip,meta;
    if(initial) {
      meta=initial;
      requireThat(same(json(files.get(source)),meta) && same(services,meta.services) && same(accounts,meta.accounts),"Unexpected initial package metadata.");
      zip=new JSZip();
      for (const id of services) {
        const path=entry(id);
        zip.file(path+".json",wire({flags:[],server:id===account?account+"+1":null}));
        if(id===account+"+1")zip.file(path+".query.graphql","");
      }
    } else {
    requireThat(item?.scope==="network" && item.version===rule.version && item.file===label+".psi" &&
      same(item.services,services) && same(item.accounts,accounts),"Installed network package identity differs.");
    const stock=recipe ? await recipe(label) : await readFile(join(dir,item.file)).catch(e=>{
      if(e.code!=="ENOENT" || !cache || !/^[a-f0-9]{64}$/.test(item.sha256))throw e;
      return readFile(join(cache,item.sha256+".psi"));
    });
    requireThat(recipe || digest(stock)===item.sha256,"Installed network package hash differs.");
    zip=await JSZip.loadAsync(stock,{checkCRC32:true});
    meta=json(await file(zip,"meta.json"));
    const {sha256,ipfs,file:originalName,...expected}=item;
    const declared=json(files.get(source));
    // Earlier Sites-based packages now publish their site through Files.
    // Only the host policy can authorize this additional boot dependency.
    const withSite=entry=>rule.siteDependency && !entry.depends.some(d=>d.name===rule.siteDependency)
      ? {...entry,depends:[...entry.depends,{name:rule.siteDependency,version:rule.version}]}:entry;
    requireThat(same(meta,expected) && same(withSite(declared),withSite(expected)),"Installed package metadata differs for "+label);
    meta=withSite(meta);
    }
    const pkg=new JSZip(), seen=new Set();
    const add=(path,data)=>{
      requireThat(!seen.has(path),"Duplicate package output "+path);
      seen.add(path);
      pkg.file(path,data,{date:new Date("2000-01-01T00:00:00Z"),createFolders:false});
    };
    add("meta.json",wire(meta));
    return {zip,meta,add,finish:()=>pkg.generateAsync({type:"nodebuffer",compression:"DEFLATE",compressionOptions:{level:7}})};
  }
  const split=rule.servicePackage;
  const site=await trusted(name,"source/network.json",split?[]:rule.services,split?[account]:rule.services);
  const services=split?await trusted(split,"source/services/package.json",rule.services,rule.services):site;
  const {zip,add}=site;
  const legacy=[rule.legacy??[]].flat();
  // These are the digests of uncompressed, reviewed modules in the
  // package and in the release. Only live receipts store SetCode hashes.
  const code={}, base={}, schemas={}, flags={};
  const siteRoot="site/"+account+"/";
  const left=new Set([...files.keys()].filter(path=>!path.startsWith("source/")));
  if (rule.interfaces) {
    const imports=json(files.get("interfaces/imports.json"));
    requireThat(rule.interfaces.every(id=>Object.hasOwn(imports.interfaces,id)), "Missing required service dependencies.");
    left.delete("interfaces/imports.json");
  }
  const take = path=>{
    requireThat(left.delete(path),"Missing or duplicate package input "+path);
    return files.get(path);
  };
  for (const who of rule.services) {
    const dest=entry(who);
    const installed=json(await file(services.zip,dest+".json"));
    base[who]=services.zip.file(dest+".wasm")?digest(await file(services.zip,dest+".wasm")):null;
    const bytes=take("server/"+who+".wasm");
    const id="schema/"+who.replace(/\+1$/,"-rpc");
    const raw=take(id+".json");
    const info=json(raw);
    if(left.has(id+".docs.json")){
      const docs=take(id+".docs.json");
      await readDocs(docs,raw);
      // Publish the original bytes to retain the documentation's schema hash.
      const path=siteRoot+"interfaces/"+who+"/service.";
      add(path+"schema.json",raw);
      add(path+"docs.json",docs);
    }
    const embedded=json(extractSchemas(bytes).get("service.schema.json"));
    requireThat(WebAssembly.validate(bytes)&&same(embedded,info)&&info.schema.service===who &&
        same(info.flags,installed.flags) && (!info.flags.length || same(info.flags,rule.flags?.[who])),"Unexpected service identity, schema or flags for @"+who);
    requireThat(info.server===installed.server || (installed.server===null && info.server===who && who!==account),
        "Cannot change the installed HTTP route for @"+who);
    // A separately named page provider serves opt-in issuers only. A package
    // may never claim its own route if the base installation had none.
    flags[who]=installed.flags;
    services.add(dest+".json",info.server===installed.server?raw:wire({...info,server:installed.server}));
    services.add(dest+".wasm",bytes);
    if (split) requireThat(same(installed,info),"The installed native service ABI must be preserved.");
    schemas[who]=info.schema;
    code[who]=digest(bytes);
    if(services.zip.file(dest+".ui-events.json"))
      services.add(dest+".ui-events.json",await file(services.zip,dest+".ui-events.json"));
    if(services.zip.file(dest+".query.graphql")) {
      const graph=files.get("source/rust/"+services.meta.exports.find(e=>e.service===who).name+"/query.graphql");
      requireThat(graph?.length,"Missing published query schema for @"+who);
      services.add(dest+".query.graphql",graph);
    }
  }
  const view=new Map([...files].filter(([p])=>left.has(p)));
  const card=listing(view,account);
  for(const part of ["site/index.html","client/client-plugin.wasm",...(rule.noCli?[]:["cli/cli.wasm"]),"appstore/listing.md","profile.json"])
    requireThat(files.get(part)?.length,"Missing network app file "+part);
  const location="/site"+(rule.listing?"/"+rule.listing:"");
  for(const path of [...left].sort()) {
    const data=take(path);
    if(path==="psibase.json")continue;
    requireThat(/^(site|appstore|cli|client)\//.test(path)||path==="profile.json"||path==="terms-of-service.md","Unknown package file "+path);
    const listingFile=path.startsWith("appstore/")||path==="profile.json"||path==="terms-of-service.md";
    const dest=(listingFile&&rule.listing?rule.listing+"/":"")+path.replace(/^site\//,"");
    requireThat(!dest.endsWith(".br") && !dest.startsWith("/") && !dest.includes("..") &&
      (listingFile||!rule.listing||!dest.startsWith(rule.listing+"/")) &&
      !legacy.includes(dest),"Reserved site path "+dest);
    const packed=dest.startsWith("_")?data:brotliCompressSync(data,{params:{[constants.BROTLI_PARAM_QUALITY]:7}});
    if(packed.length<data.length)add(siteRoot+dest+".br",packed);
    else add(siteRoot+dest,data);
  }
  for(const pinned of legacy) {
    const keep=siteRoot+pinned+".br";
    add(keep,await file(zip,keep));
  }
  // Reuse the system package's initializers. Its origin is the installed
  // SDK. The new listing uses only the validated display fields.
  const script="script/postinstall.json";
  const actions=zip.file(script)?json(await file(zip,script)):[];
  // The store depends on this package. Register the listing only after
  // installation to preserve the original dependency order.
  const list = {sender:account,service:"appstore",method:"listIfReady",data:{folder:location,name:card.title,line:card.summary,category:card.category}};
  add(script,wire(rule.skipSetup?[]:actions.filter(a=>!(a.service==="appstore" && a.method.toLowerCase()==="listifready"))));
  // Boot-only initializers (including guest creation) must never run twice.
  const companion=split?{name:split,bytes:await services.finish()}:null;
  const bytes=await site.finish();
  return {bytes,companion,list,card,name,account,location,code,base,schemas,flags,dir,services:rule.services};
}

// Read the served, decoded bytes, including the supervisor plugin and CLI.
// Files serves compressed app resources only to clients that accept Brotli.
export const currentFile = (chain, account, path) => new Promise((resolve,reject) => {
  const req = get({
    socketPath: chain.socket,
    agent: false,
    headers: {Host:account+"."+chain.host,"x-psibase-local":"1","Accept-Encoding":"br"},
    path
  },res=>{
    let length=0;const parts=[];
    res.on("error",reject);
    res.on("data",b=>{
      if ((length+=b.length)>32*1024*1024) return res.destroy(Error("Site response too large"));
      parts.push(b);
    });
    res.on("end",()=>{
      try{
        requireThat(res.statusCode===200,account+" "+path+" returned HTTP "+res.statusCode);
        const data=Buffer.concat(parts);
        resolve(res.headers["content-encoding"]==="br" ? brotliDecompressSync(data,{maxOutputLength:32*1024*1024}) : data);
      }catch(e){reject(e)}
    });
  });
  req.on("error",reject);
  req.setTimeout(18000,()=>req.destroy(Error("Local package read timed out")));
});

export async function installNetwork({prefix,chain,api,files,bundle,approval,onLog}) {
  const {root,cli,gql,request}=api;
  const network=json(files.get("source/pside.json")).network;
  const account=json(files.get("psibase.json")).account;
  requireThat(approval===account && typeof account==="string","Select the local network package upgrade in PsiDE first.");
  requireThat(!files.has("source/tools/target-network.mjs"),"Network packages cannot run project preparation scripts.");
  onLog("Checking the trusted boot package and all service accounts…");
  const policy=Object.hasOwn(policies,network.name) && policies[network.name];
  requireThat(policy && policy.account===account, "Unknown network package.");
  const stock=join(prefix,"share/psibase/packages");
  const needed=policy.requiredPackages??[];
  const names=[network.name,...needed,...(policy.servicePackage?[policy.servicePackage]:[])];
  let directory=stock;
  // Thin kits fetch reviewed sources only when this approved installation
  // actually needs a missing external package. Non-pinned project metadata
  // cannot name a repository, select a revision or trigger a download.
  const pins=await read(join(stock,"external-apps.lock.json")).catch(e=>{
    if(e.code!=="ENOENT")throw e;
  });
  if(pins){
    const missing=await Promise.all(names.map(async name=>{
      if(!Object.hasOwn(pins.packages,name))return false;
      try{await access(join(stock,name+".psi"));return false;}
      catch(e){if(e.code!=="ENOENT")throw e;return true;}
    }));
    if(missing.some(Boolean)){
      const supply=supplier({prefix,dir:root,lock:pins,signal:new AbortController().signal,onLog});
      directory=await materialize({packages:stock,cache:join(root,"bundles"),names,lock:pins,onLog,supply});
    }
  }
  const pkg=await packageNetwork({prefix,files,cache:join(root,"bundles/objects")});
  pkg.dir=directory;
  // Runtime packages are host choices. Never install an arbitrary dependency
  // from the checkout, take over an existing account, or replace a running relay.
  if(needed.length){
    const index=await read(join(pkg.dir,"index.json"));
    for(const name of needed){
      const row=index.find(r=>r.name===name);
      requireThat(row?.scope==="network" && row.file===name+".psi" && row.services?.length,
        "Missing "+name+". Run the corresponding service in Home first.");
      const active=await Promise.all(row.services.map(async id=>
        (await gql("setcode",'{code(account:"'+id+'"){codeHash}}')).code?.codeHash));
      if(active.every(Boolean))continue;
      requireThat(!active.some(Boolean),"Incomplete installation of "+name);
      for(const id of row.accounts){
        requireThat(!(await gql("accounts",'{getAccount(accountName:"'+id+'"){authService}}')).getAccount,
          "Existing account cannot be adopted by "+name);
      }
      requireThat(digest(await readFile(join(pkg.dir,row.file)))===row.sha256,"Changed dependency "+name);
      onLog("Installing reviewed local dependency "+name+"…");
      await cli(["install","-y","--package-source",pkg.dir,name]);
    }
  }
  const target={
    contract:id=>request("packages","/schema?service="+encodeURIComponent(id),{raw:true}),
    querySchema:id=>request(id,"/pql-schema",{raw:true}),
    plugin:id=>currentFile(chain,id,"/client/client-plugin.wasm")
  };
  const dependencies=await checkReleaseDependencies(files,null,null,target);
  if(dependencies) onLog("Checked service dependencies against the local chain.");
  const journal=join(root,"deployment-"+account+".json");
  const optional=path=>read(path).catch(e=>{if(e.code!=="ENOENT")throw e;return null});
  const prior=await optional(journal);
  const intent=journal+".upgrading";
  const planned=await optional(intent);
  const save=async (path,value)=>{
    const tmp=path+"."+randomUUID();
    await writeFile(tmp,wire(value),{mode:0o600,flag:"wx"});
    await rename(tmp,path);
  };
  const services=pkg.services;
  const inspect=async()=>{

    const query=services.map((who,i)=>"s"+i+':code(account:"'+who+'"){flags codeHash}').join(" ");
    const rows=await gql("setcode","{"+query+"}");
    return Object.fromEntries(services.map((who,i)=>{
      const row=rows["s"+i];
      if(!row && (policy.bootstrap || policy.allowInstall)) return [who,null];
      requireThat(row && same(row.flags,pkg.flags[who]),"Unexpected installed flags at @"+who);
      return [who,row.codeHash.toLowerCase()];
    }));
  };
  const resolve=async path=>(await gql("ipfs",'{resolve(account:"'+account+'",folder:"",path:'+JSON.stringify(path)+'){handle}}')).resolve?.handle;
  const listed=async()=>(await gql("appstore",'{app(account:"'+account+'"){card{name version}}}')).app?.card;
  const decoded=new Map();
  const matches=(stored,...candidates)=>matchStoredModules(gql,stored,candidates,decoded);
  const before=await inspect();
  const fresh=!!(policy.bootstrap || policy.allowInstall) && services.every(n=>before[n]===null);
  if(fresh) {
    requireThat(!prior && !await resolve("/site") && !await listed(),"The account already has content.");
    for(const id of services){
      const {owner}=await gql("auth-delg",'{owner(account:"'+id+'"){owner}}');
      const {current}=await gql("accounts",'{current:getAccount(accountName:"'+id+'"){authService}}');
      requireThat(!current || (policy.allowInstall && current.authService==="auth-delg" && owner?.owner==="root"),"Existing account cannot be adopted by this app.");
    }
  }
  const hash=pkg.companion?digest(wire([digest(pkg.companion.bytes),digest(pkg.bytes)])):digest(pkg.bytes);
  const ours=prior?.network===network.name && prior.account===account && prior.chainId===chain.chainId &&
    same(prior.services,services) && same(prior.code,services.map(n=>before[n])) &&
    prior.site===await resolve("/site");
  // Restart the exact verified package if the node stopped between
  // installing the code and listing the site. Never adopt an unknown edit.
  const restart=planned?.chainId===chain.chainId && planned.account===account &&
    planned.packageHash===hash && planned.bundle===bundle && await matches(before,pkg.code);
  requireThat(fresh || ours || restart || (!prior && await matches(before,pkg.base,...(policy.previous??[]))),"This installation has changed outside PsiDE. Use a fresh private chain.");
  const unchanged=!!ours && hash===prior.packageHash;
  const record={account,network:network.name,chainId:chain.chainId,bundle,name:pkg.card.title,services,modules:services.map(n=>pkg.code[n]),packageHash:hash};
  const temp=await mkdtemp(join(root,"network-"));
  try{
    const artifact=join(temp,network.name+".psi");
    await writeFile(artifact,pkg.bytes,{mode:0o600,flag:"wx"});
    if(!unchanged){
      await save(intent,record);
      onLog("Upgrading "+network.name+" on this Mac · "+services.map(n=>"@"+n).join(", "));
      if(!fresh)await api.provision(account,1000000);
      const artifacts=[artifact];
      if(pkg.companion) {
        const extra=join(temp,pkg.companion.name+".psi");
        await writeFile(extra,pkg.companion.bytes,{mode:0o600,flag:"wx"});
        artifacts.unshift(extra);
      }
      await checkReleaseDependencies(files,null,dependencies,target);
      await cli(["install",...(fresh?[]:["--reinstall"]),"-y","--package-source",pkg.dir,...artifacts]);
      if(fresh)await api.provision(account,1000000);
    }
    const entry=await listed();
    if (!unchanged || entry?.version!==await resolve(pkg.location) || entry?.name!==pkg.card.title) {
      onLog("Updating the Home listing…");
      await cli(["push","-"],wire([pkg.list]));
    }
    const after=await inspect();
    const card=await listed();
    record.site=await resolve("/site");record.cid=await resolve(pkg.location);
    // Pin the exact representation on success. Retain the original
    // hashes across an unchanged reopen, even for equivalent encodings.
    requireThat(!unchanged || same(before,after),"Network code changed while reopening.");
    requireThat(await matches(after,pkg.code)&&record.site&&record.cid&&card?.name===record.name&&card.version===record.cid,"The installed package or listing differs from the verified build.");
    for(const who of services){
      const schema=await request("packages","/schema?service="+encodeURIComponent(who));
      requireThat(same(schema,pkg.schemas[who]),"Installed schema differs at @"+who);
    }
    for (const [path,bytes] of files) {
      if (!/^(site|client|cli|appstore)\//.test(path) && path!=="profile.json")continue;
      if (path.startsWith("site/_"))continue;
      const uri = path.startsWith("appstore/") || path==="profile.json" ?
        pkg.location.slice(5)+"/"+path : "/"+path.replace(/^site\//,"");
      const content=await currentFile(chain,account,uri);
      requireThat(digest(content)===digest(bytes),"Installed bytes differ at "+uri);
    }
    record.code=services.map(n=>after[n]);
    await save(journal,record);
    await rm(intent,{force:true});
    onLog("Verified all "+services.length+" services and the Home listing for @"+account);
    return {...record,unchanged};
  }finally{await rm(temp,{force:true,recursive:true})}
}
