import { test } from "node:test";
import assert from "node:assert/strict";
import { sourcePath, readSource } from "./source.mjs";
import { deploy } from "./deploy.mjs";

const folder="bafybeihpenl7kwn6h22fwujldfwwlaztj5jv2h3xfhsbr2ol5ygblsp3vi";
const make=(s)=>new URL("/local-source/"+s,"http://127.0.0.1");
test("only canonical public Files IDs and the bounded folder cursor are forwarded",()=>{
  const path="ipfs/"+folder;
  for(const suffix of ["","?first=200&after=","?first=200&after=site%2Findex.html"])
    assert.equal(sourcePath(make(path+suffix)),"/"+path+suffix);
  for(const value of ["native/admin","ipfs/../../native/status","ipfs/unknown","ipfs/@alice",
    path+"/extra",path+"?first=999&after=",path+"?first=200&after=x&admin=yes",path+"?proxy=another",
    path+"?first=200&after="+"x".repeat(2049),path.slice(0,-1)+"b"])
    assert.equal(sourcePath(make(value)),undefined);
});
test("unavailable local chain fails closed and does not try a remote gateway",async()=>{
  let status;
  await readSource(null,make("ipfs/"+folder),{setHeader(){},writeHead(code){status=code},end(){}});
  assert.equal(status,503);
});
test("listing requires an explicit boolean before any build or deployment calls",async()=>{
  for(const list of [1,"true",{},null]) await assert.rejects(deploy({list}),/whether to list/);
});
