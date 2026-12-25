import assert from "node:assert/strict";
import test from "node:test";
import {githubVault} from "../github-vault.mjs";

const token = "github_pat_FAKE_0123456789_test_only";
const repo = "Team/Project";
const origin = "https://pside.dev.localhost:9657";
const next = () => new Promise(resolve => setImmediate(resolve));

// Asynchronous IndexedDB requests with transaction completion separate from
// the initial open. Only cloned bytes enter the database.
function storage() {
  const rows = new Map();
  return {rows,open(name,version) {
    assert.equal(name,"pside-vault-cache");
    assert.equal(version,1);
    const db = {
      close() {},
      transaction(name,mode) {
        assert.equal(name,"sealed");
        const tx = {
          abort() { tx.stopped = true; tx.onabort?.(); },
          objectStore() {
            const request = fn => {
              const r = {};
              queueMicrotask(()=>{
                if(tx.stopped) return;
                r.result = structuredClone(fn());
                tx.oncomplete();
              });
              return r;
            };
            return {
              getKey: k=>request(()=>rows.has(JSON.stringify(k)) ? k : undefined),
              get: k=>request(()=>rows.get(JSON.stringify(k))),
              put: (value,k)=>request(()=>{
                assert.equal(mode,"readwrite");
                rows.set(JSON.stringify(k),structuredClone(value));
              }),
              delete: k=>request(()=>{rows.delete(JSON.stringify(k));}),
            };
          },
        };
        return tx;
      },
    };
    const r={result:db};
    queueMicrotask(()=>r.onsuccess());
    return r;
  }};
}

function fixture(options={}) {
  const page = { location:{origin}, document:{querySelector:()=>true},
    parent:{}, indexedDB:storage(), ...options };
  const home = new URL(page.location.origin);
  home.hostname = "home."+home.hostname.split(".").slice(1).join(".");
  let receive;
  page.addEventListener=(kind,listener)=>{assert.equal(kind,"message");receive=listener};
  page.removeEventListener=()=>{receive=null};
  const state = {service:"pside",user:"alice",session:1};
  const calls = [];
  let stateChanged, value, changes=0;
  const plugin = {
    state:()=>state,
    onState(fn){ stateChanged=fn; fn(state); },
    async seal(name,bytes,account) {
      assert.equal(account,state.user);
      assert.match(name,/^[a-z0-9][a-z0-9._-]{0,63}$/);
      assert.equal(name.length,64);
      calls.push({name,account,method:"seal",bytes});
      value={name,account,token:new TextDecoder().decode(bytes)};
      return new Uint8Array(256).fill(7);
    },
    async unseal(name,bytes,account) {
      assert.equal(account,state.user);
      assert.equal(value.name,name);
      assert.equal(value.account,account);
      if (bytes.some(b=>b!==7)) throw {code:"refused",message:token};
      const plain=new TextEncoder().encode(value.token);
      calls.push({name,account,method:"unseal",bytes:plain});
      return plain;
    },
  };
  function hello(data={}, envelope={}) {
    receive?.({origin:home.origin,source:page.parent,...envelope,
      data:{dock:1,type:"hello",account:state.user,carries:["seal"],supervisor:true,...data}});
  }
  function switchUser(user) {
    Object.assign(state,{user,session:state.session+1});
    stateChanged?.(state);
    hello();
  }
  const start=(data={})=>githubVault(()=>changes++, page, async()=>{
    if(data)hello(data);
    return {clientPlugin:()=>plugin};
  });
  return {page,state,plugin,calls,hello,switchUser,start,changes:()=>changes};
}

test("non-Home, delegated, unsupported and spoofed contexts never open the cache", async () => {
  assert.equal(await githubVault(),null);
  for (const options of [{location:{origin:"https://other.dev.localhost"}},{document:{querySelector:()=>false}},
      {indexedDB:undefined},{location:{origin:"http://pside.example"}}])
    assert.equal(await fixture(options).start(),null);
  const top=fixture();top.page.parent=top.page;
  assert.equal(await top.start(),null);
  assert.equal(await fixture().start({level:"admin"}),null);
  assert.equal(await fixture().start({carries:[]}),null);
  const unsupported=fixture();delete unsupported.plugin.unseal;
  assert.equal(await unsupported.start(),null);
  const f=fixture(), vault=await f.start(null);
  f.hello({}, {origin:"https://home.dev.localhost:9658"});
  f.hello({}, {source:{}});
  f.hello({account:"bob"});
  assert.equal(vault.user(),null);
  assert.equal(await vault.has(repo),false);
  await assert.rejects(vault.save(repo,token),/Home/);
  f.hello();
  assert.equal(vault.user(),"alice");
  f.hello({level:"read"});
  await assert.rejects(vault.load(repo),/Home/);
  assert.equal(f.calls.length,0);
});

test("store only sealed bytes, normalized per repo, principal, origin and app",async()=>{
  const f=fixture(), vault=await f.start();
  assert.equal(await vault.load(repo),"");
  await vault.save(repo,token);
  const rows=f.page.indexedDB.rows;
  assert.equal(rows.size,1);
  const [[key,bytes]]=rows;
  assert.deepEqual(JSON.parse(key),[origin,"pside","alice",f.calls[0].name]);
  assert.ok(!key.includes("project") && !key.includes(token));
  assert.deepEqual(bytes,new Uint8Array(256).fill(7));
  assert.equal(await vault.has("TEAM/project"),true);
  assert.equal(f.calls.length,1,"Presence checks never open secrets");
  assert.equal(await vault.load("team/project"),token);
  assert.ok(f.calls.every(c=>c.bytes.every(b=>b===0)),"clear temporary buffers");
  assert.equal(await vault.load("other/project"),"");
  const another=fixture({location:{origin:"https://pside.other.test"},indexedDB:f.page.indexedDB});
  assert.equal(await (await another.start()).has(repo),false);
  const before=f.changes();
  f.switchUser("bob");
  assert.equal(await vault.load(repo),"");
  assert.ok(f.changes()>before);
  f.switchUser("alice");
  await vault.forget(repo);
  assert.equal(rows.size,0);
  assert.equal(await vault.load(repo),"");
  assert.equal(f.calls.length,2,"forget requires no Vault unlock");
});

test("validate both input and opened tokens, redact storage and Vault errors",async()=>{
  const f=fixture(), vault=await f.start();
  for(const secret of ["","ghp_FAKE","github_pat_","github_pat_a\n",null,token+" ",token.repeat(10)])
    await assert.rejects(vault.save(repo,secret),/fine-grained/);
  for(const bad of ["x","https://github.com/x/y","x/..","x/y/z","a/"+token,"..//x",null])
    await assert.rejects(vault.save(bad,token),/owner\/repository/);
  assert.equal(f.calls.length,0);
  await vault.save(repo,token);
  f.plugin.unseal=async()=>new TextEncoder().encode("wrong-credential-format");
  await assert.rejects(vault.load(repo),/Cannot open/);
  for(const [code,re] of [["locked",/Unlock/],["another-account",/account/],["refused",/Cannot open/],["other",/unavailable/]]) {
    f.plugin.unseal=async()=>{throw {code,message:token}};
    await assert.rejects(vault.load(repo),e=>re.test(e.message) && !e.message.includes(token));
  }
  f.page.indexedDB.open=()=>{throw Error(token)};
  await assert.rejects(vault.has(repo),e=>/device/.test(e.message)&&!e.message.includes(token));
});

test("account changes invalidate pending operations, including switch-back",async()=>{
  const f=fixture(), vault=await f.start();
  let entered,release;
  const started=new Promise(ok=>entered=ok);
  f.plugin.seal=async()=>{
    entered();
    return await new Promise(ok=>release=ok);
  };
  const write=vault.save(repo,token);
  await started;
  f.switchUser("bob");
  f.switchUser("alice");
  await assert.rejects(write,/session changed/);
  release(new Uint8Array(256));
  await next();
  assert.equal(f.page.indexedDB.rows.size,0);
});

test("abort while unlocking prevents delivery and wipes late bytes",async()=>{
  const f=fixture(), vault=await f.start();
  await vault.save(repo,token);
  const a=new AbortController();
  let entered,release;
  const started=new Promise(ok=>entered=ok);
  f.plugin.unseal=async()=>{
    entered();
    return await new Promise(ok=>release=ok);
  };
  const read=vault.load(repo,a.signal);
  await started;
  a.abort(Error(token));
  await assert.rejects(read,e=>e.name==="AbortError" && !e.message.includes(token));
  const plain=new TextEncoder().encode(token);
  release(plain);await next();
  assert.ok(plain.every(b=>b===0));
  await assert.rejects(vault.forget(repo,a.signal),{name:"AbortError"});
  assert.equal(await vault.has(repo),true);
});
