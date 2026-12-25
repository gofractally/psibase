import {test} from "node:test";
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {fetchGitHub,pushGitHub} from "../github.mjs";
import {treeId} from "../git.mjs";

const bytes = s => new TextEncoder().encode(s);
const oid = letter => letter.repeat(40);
const id = data => createHash("sha1").update("blob " + data.length + "\0").update(data).digest("hex");
const token = "github_pat_pretend_fine_grained_token";
const base = "https://api.github.com/repos/example/demo";
const branch = "feature/campaign";
const repo = "example/demo";
const head = oid("1"), tree = oid("2");
const ref = sha => ({ref:"refs/heads/"+branch,object:{type:"commit",sha}});
const row = (path,data,mode="100644") => ({path,mode,type:"blob",sha:id(data),size:data.length});
const json = (body,status=200) => Response.json(body,{status});

// An isolated fake Git REST repository. All tests replace fetch before invoking the transport.
function mock(t,modify=()=>{}) {
  const calls=[],blobs=new Map(), entries=new Map();
  const root={path:"ui",mode:"040000",type:"tree",sha:oid("6")};
  const add=(path,data,mode)=>{
    const entry=row(path,data,mode);
    entries.set(path,entry);
    blobs.set(entry.sha,data);
  };
  add("README.md",bytes("Keep me"));
  add("ui/main.tsx",bytes("current"),"100755");
  add("ui/mark.png",Uint8Array.of(0,255,130,98));
  add(".gitignore",bytes("ignored"));
  let candidate=new Map(), refReads=0;
  const getTree=(sha,items)=>({sha,truncated:false,tree:[root,...items.values()]});
  t.mock.method(globalThis,"fetch",async(url,opts)=>{
    assert.ok(url.startsWith(base));
    assert.equal(opts.redirect,"error");
    assert.equal(opts.cache,"no-store");
    assert.equal(opts.credentials,"omit");
    assert.equal(opts.referrerPolicy,"no-referrer");
    assert.ok(!url.includes(token) && !opts.body?.includes(token));
    const path=url.slice(base.length), body=opts.body&&JSON.parse(opts.body), key=opts.method+" "+path;
    const call={key,body,auth:opts.headers.Authorization};
    calls.push(call);
    const alternate=modify({key,body,entries,candidate,refReads,blobs});
    if(alternate)return alternate;
    if(key==="GET ")return json({default_branch:branch});
    if(key==="GET /git/ref/heads/"+branch){refReads++;return json(ref(head));}
    if(key==="GET /git/commits/"+head)return json({sha:head,parents:[{sha:oid("0")}],tree:{sha:tree},author:{name:"Ada"},message:"First"});
    if(key==="GET /git/trees/"+tree+"?recursive=1")return json(getTree(tree,entries));
    if(key.startsWith("GET /git/blobs/")){
      const sha=path.split("/").pop();
      const data=blobs.get(sha);
      const content=Buffer.from(data).toString("base64").replace(/..../g,"$&\n");
      return json({sha,content,size:data.length,encoding:"base64"});
    }
    if(key==="POST /git/blobs"){
      assert.equal(body.encoding,"base64");
      const data=Buffer.from(body.content,"base64");
      const sha=id(data);
      blobs.set(sha,data);
      return json({sha},201);
    }
    if(key==="POST /git/trees"){
      assert.equal(body.base_tree,tree);
      candidate=new Map(entries);
      for(const item of body.tree){
        if(item.sha===null)candidate.delete(item.path);
        else candidate.set(item.path,{...item,size:blobs.get(item.sha).length});
      }
      return json({sha:oid("3"),truncated:false},201);
    }
    if(key==="GET /git/trees/"+oid("3")+"?recursive=1")return json(getTree(oid("3"),candidate));
    if(key==="POST /git/commits"){
      assert.deepEqual(body.parents,[head]);
      return json({sha:oid("4"),message:body.message,parents:body.parents.map(sha=>({sha})),tree:{sha:body.tree},author:{name:"Pat"}},201);
    }
    if(key==="PATCH /git/refs/heads/"+branch){
      assert.deepEqual(body,{sha:oid("4"),force:false});
      return json(ref(body.sha));
    }
    assert.fail(key);
  });
  return calls;
}

const push = changes => ({repo,branch,head,token,message:"Change",files:new Map([["ui/main.tsx",bytes("new")]]),...changes});

test("public fetch resolves a default branch, reads binary Git blobs and leaves hidden files remote",async t=>{
  const calls=mock(t);
  const result=await fetchGitHub({repo});
  assert.deepEqual([result.branch,result.head,result.tree,result.parent,result.author],[branch,head,tree,oid("0"),"Ada"]);
  assert.equal(result.preserved,1);
  assert.deepEqual(result.files.get("ui/mark.png"),Uint8Array.of(0,255,130,98));
  assert.equal(result.files.size,3);
  assert.ok(!result.files.has(".gitignore"));
  assert.equal(calls.filter(x=>x.key.startsWith("GET /git/blobs")).length,3);
  assert.ok(calls.every(c=>c.auth===undefined));
});

test("private read and push are pinned to the GitHub origin, update only the reviewed copy and use one real parent",async t=>{
  const calls=mock(t);
  const old=await fetchGitHub({repo,branch,token});
  const options=push({removed:["ui/mark.png"]});
  options.files.set("Note.txt",bytes("new"));
  const saved=pushGitHub(options);
  options.files.get("ui/main.tsx")[0]=10;
  options.removed.push("README.md");
  const next=await saved;
  assert.deepEqual([next.parent,next.head,next.branch,next.tree],[old.head,oid("4"),branch,oid("3")]);
  assert.ok(!JSON.stringify([next,old]).includes(token));
  assert.ok(calls.every(c=>c.auth==="Bearer "+token));
  assert.equal(calls.filter(c=>c.key==="POST /git/blobs").length,1);
  const result=calls.find(c=>c.key==="POST /git/trees").body;
  assert.deepEqual(result.tree,[
    {path:"ui/mark.png",type:"blob",mode:"100644",sha:null},
    {path:"ui/main.tsx",type:"blob",mode:"100755",sha:id(bytes("new"))},
    {path:"Note.txt",type:"blob",mode:"100644",sha:id(bytes("new"))},
  ]);
  assert.equal(calls.at(-1).key,"PATCH /git/refs/heads/"+branch);
  assert.equal(calls.filter(c=>c.key==="GET /git/ref/heads/"+branch).length,3);
  assert.equal(await treeId(next.files),await treeId(new Map([["ui/main.tsx",bytes("new")],["Note.txt",bytes("new")]])));
});

test("no-op, stale head and absent removals never write",async t=>{
  const calls=mock(t);
  const existing=await fetchGitHub({repo,branch});
  assert.ok((await pushGitHub(push({files:existing.files}))).unchanged);
  await assert.rejects(pushGitHub(push({head:oid("7")})),/branch changed/);
  await assert.rejects(pushGitHub(push({removed:["missing"]})),/tracked/);
  await assert.rejects(pushGitHub(push({files:new Map([["ui",bytes("replace folder")]])})),/directory/);
  assert.ok(calls.every(c=>c.key.startsWith("GET ")));
});

test("concurrent edits before and during ref update never enable a force push",async t=>{
  let race=true;
  const calls=mock(t,({key,refReads})=>{
    if(race&&key.startsWith("GET /git/ref/")&&refReads>0)return json(ref(oid("5")));
    if(key.startsWith("PATCH"))return json({reason:"protected branch"},422);
  });
  await assert.rejects(pushGitHub(push()),/branch changed/);
  assert.ok(calls.every(c=>!c.key.startsWith("PATCH")));
  race=false;
  await assert.rejects(pushGitHub(push()),/branch changed/);
  assert.equal(calls.filter(c=>c.key.startsWith("PATCH")).length,1);
  assert.equal(calls.at(-1).body.force,false);
});

test("tree verification catches server omission of unrelated files",async t=>{
  const calls=mock(t,({key,candidate})=>{
    if(key.startsWith("GET /git/trees/"+oid("3"))) candidate.delete(".gitignore");
  });
  await assert.rejects(pushGitHub(push()),/unrelated/);
  assert.ok(!calls.some(c=>c.key.startsWith("PATCH") || c.key==="POST /git/commits"));
});

test("refuses unsafe names, keys, submodules, symlinks, truncation, duplicate paths and oversized files before any download",async t=>{
  let entries;
  const calls=mock(t,({key})=>key.startsWith("GET /git/trees/")?json({sha:tree,truncated:entries===null,tree:entries??[]}):null);
  const normal=row("README.md",bytes("a"));
  for(entries of [null,[normal,normal],[normal,{...normal,path:"Readme.md"}],
      [{...normal,path:"../x"}],[{...normal,path:".GiT/config"}],[{...normal,path:"a\\b"}],
      [{...normal,mode:"160000",type:"commit"}],[{...normal,mode:"120000"}],[{...normal,size:10*1024*1024}],
      ...["p12","pem","PFX","key"].map(ext=>[{...normal,path:"identity."+ext}])]){
    await assert.rejects(fetchGitHub({repo,branch}));
  }
  assert.ok(calls.every(c=>!c.key.includes("/blobs/")));
});

test("an initialized README repository can receive a project while preserving unrelated files",async t=>{
  const calls=mock(t,({key,candidate,entries})=>{
    if(key.startsWith("GET /git/trees/")){
      const original=key.includes("/"+tree+"?");
      const onlyFiles=original?entries:candidate;
      onlyFiles.delete("ui/main.tsx");onlyFiles.delete("ui/mark.png");
      return json({sha:original?tree:oid("3"),truncated:false,tree:[...onlyFiles.values()]});
    }
  });
  const result=await fetchGitHub({repo,branch});
  assert.deepEqual([...result.files.keys()],["README.md"]);
  const next=await pushGitHub(push({files:new Map([["pside.json",bytes("{}")]])}));
  assert.equal(next.parent,result.head);
  const update=calls.find(c=>c.key==="POST /git/trees");
  assert.deepEqual(update.body.tree.map(r=>r.path),["pside.json"]);
});

test("incorrect commit ancestry cannot reach a ref update",async t=>{
  const calls=mock(t,({key})=>key==="POST /git/commits"
    ?json({sha:oid("4"),tree:{sha:oid("3")},parents:[{sha:oid("7")}]},201):null);
  await assert.rejects(pushGitHub(push()),/invalid GitHub/);
  assert.ok(!calls.some(c=>c.key.startsWith("PATCH")));
});

test("a mismatched blob digest aborts the checkout",async t=>{
  mock(t,({key,blobs})=>{
    if(key.startsWith("GET /git/blobs/")){
      const sha=key.split("/").pop(),size=blobs.get(sha).length;
      return json({sha,size,encoding:"base64",content:Buffer.alloc(size,17).toString("base64")});
    }
  });
  await assert.rejects(fetchGitHub({repo,branch}),/identity/);
});

test("credentials, unsupported targets and cancelled requests are rejected before transport",async t=>{
  const calls=mock(t);
  for(const bad of [{repo:"x/.."},{repo:"x/y?secret"},{branch:"..//main"},{branch:"x/../../y"},
      {token:""},{token:"ghp_fake"},{message:token},{files:new Map([["notes.md",bytes(token)]])},
      {signal:AbortSignal.abort()},{files:new Map([["id.key",bytes("secret")]])}])
    await assert.rejects(pushGitHub(push(bad)));
  assert.equal(calls.length,0);
});

test("network and access errors expose no URL, body, source or token",async t=>{
  let deny=false;
  mock(t,()=>{
    if(deny)return json({message:"sensitive "+token},403);
    throw Error("secret query "+token);
  });
  await assert.rejects(fetchGitHub({repo,branch,token}),e=>/reach/.test(e.message)&&!e.message.includes(token));
  deny=true;
  await assert.rejects(pushGitHub(push()),e=>/denied/.test(e.message)&&!e.message.includes(token));
});
