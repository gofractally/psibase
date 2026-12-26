import assert from "node:assert/strict";
import test from "node:test";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { brotliCompressSync } from "node:zlib";
import { pathToFileURL } from "node:url";
const root = process.env.PSIDE_RESOURCES || join(import.meta.dirname,"Resources");
const {matchStoredModules: matches} = await import(pathToFileURL(join(root,"host/network.mjs")));
const hash = data=>createHash("sha256").update(data).digest("hex");
// Actual Rust psibase_code::compress_code (11) and compress_code_quick (2)
// from f51c16cb95, using the Wasm custom section below.
const moduleBytes=Buffer.concat([Buffer.from("0061736d010000000088200766697874757265","hex"), Buffer.from("psibase-code-v1!".repeat(256))]);
const expected=hash(moduleBytes);
const full=Buffer.from("1f1210f8c5f2f6925259ff20c6c7d93e18f39810552c1f16021f4062dd91503d00f8c1377dfb2c4cd32c062ea3826f8a01","hex");
const quick=Buffer.from("1f12100080aaaaaaea9ff5a497ab2adce5a0c7a3a8aa28801c1454414555410f471d8083b1201293c40077dadc3c540f00c0d61d00fce09bbe7d964cd3cc26544615ba29c2","hex");
const run=(b,override={})=>matches(async (service,q)=>{
  assert.equal(service,"setcode");assert.equal(q,'{code(account:"ex+1"){codeHash codeHex}}');
  return {code:{codeHash:hash(b).toUpperCase(),codeHex:b.toString("hex").toUpperCase(),...override}};
},{"ex+1":hash(b)},[{"ex+1":expected}]);
test("full and genesis code have different stored IDs for one module",async()=>{
  assert.ok(WebAssembly.validate(moduleBytes));
  assert.equal(new Set([expected,hash(full),hash(quick)]).size,3);
  for(const b of [full,quick])assert.equal(await run(b),true);
});
test("raw Wasm, missing optional rows and historical package maps stay compatible",async()=>{
  const unused=()=>assert.fail("Unnecessary code read");
  assert.equal(await matches(unused,{ex:expected},[{ex:hash(full)},{ex:expected}]),true);
  assert.equal(await matches(unused,{ex:null},[{ex:expected}]),false);
  assert.equal(await matches(unused,{ex:null},[{ex:null}]),true);
});
test("reject invalid hex, changed hash and wrong bytes",async()=>{
  for(const codeHex of ["", "0", "AB!F", full.toString("hex")+"gg", null])await assert.rejects(run(full,{codeHex}),/Invalid stored/);
  await assert.rejects(run(full,{codeHash:hash(quick)}),/Invalid stored/);
  await assert.rejects(run(full,{codeHex:quick.toString("hex")}),/digest mismatch/);
});
test("reject wrong module, truncated, trailing and oversized streams",async()=>{
  assert.equal(await run(brotliCompressSync(Buffer.from("other module"))),false);
  await assert.rejects(run(full.subarray(0,8)),/Invalid or oversized/);
  await assert.rejects(run(Buffer.concat([quick,full])),/Trailing/);
  await assert.rejects(run(brotliCompressSync(Buffer.alloc(15*1024*1024+1),{params:{1:1}})),/oversized/);
});
test("a package cannot mix services from two approved revisions",async()=>{
  const old=hash(full),newer=hash(quick);
  assert.equal(await matches(async()=>({code:{codeHash:newer,codeHex:quick.toString("hex")}}),
    {one:expected,two:newer},[{one:expected,two:old},{one:old,two:expected}]),false);
});
