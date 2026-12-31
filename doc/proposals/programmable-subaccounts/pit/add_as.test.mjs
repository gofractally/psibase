import test from "node:test";
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {openTransaction,encode} from "../supervisor/add_as.mjs";
import {issue,fixture,createKey,signLocal,verifyProof,transferPair} from "./example.mjs";
import {encodeOffer,staticCheck,readClaim} from "./evidence.mjs";
const frozen=JSON.parse(await readFile(new URL("quote-vector.json",import.meta.url),"utf8"));
const quote=Object.fromEntries(Object.entries(frozen.quote).map(([k,v])=>
  [k,["id","chain","key"].includes(k)?v:BigInt(v)]));
const hex=b=>Buffer.from(b).toString("hex");
const fingerprint=async key=>hex(await crypto.subtle.digest("SHA-256",Buffer.from(key,"hex")));
const binary=await encodeOffer({quote,proof:frozen.signature});
test("a real signed 220-byte statement produces the exact policy claim and proof",async()=>{
  assert.equal(binary.claim.length,169);assert.equal(binary.proof.length,133);
  assert.equal(hex(binary.claim),frozen.rawData);assert.equal(hex(binary.proof),frozen.proof);
  assert.equal(await staticCheck(binary),true);
  const {revision,key,...terms}=quote;
  assert.deepEqual(readClaim(binary.claim),{...terms,keyHash:await fingerprint(key)});
});
for(const [name,k,i] of [["price","claim",105],["key identity","claim",150],["revision","proof",0],
  ["public key","proof",13],["signature","proof",85]])test("static check rejects modified "+name,async()=>{
  const other=structuredClone(binary);other[k][i]^=1;
  assert.equal(await staticCheck(other).catch(()=>false),false);
});
test("a new peer revision can change the proof without changing live terms",async()=>{
  const f=await fixture();
  const a=await encodeOffer(await issue(f.q,f.maker));
  const b=await encodeOffer(await issue({...f.q,revision:5n},f.maker));
  assert.deepEqual(a.claim,b.claim);assert.notDeepEqual(a.proof,b.proof);
  assert.ok(await staticCheck(b));
});

// Example adapters for the wallet and a separate node. No balances or live
// authorizations are supplied to the generic host. Full ledger tests live in example.test.mjs.
async function run({count=1,otherKey=false,badProof=false,hold=false}={}){
  const f=await fixture(),users=new Map(),offers=[],expected=[];
  for(let i=0;i<count;i++){
    const maker=f.child+BigInt(i),key=await createKey();
    const q={...f.q,maker};
    const offer=await issue(q,otherKey?f.carol:key);
    const pieces=await encodeOffer(offer);
    if(badProof)pieces.proof[132]^=1;
    const calls=transferPair(offer.quote,f.user,50000000n).map(({sender,service,method,...data})=>
      ({sender,service:99n,method,data:encode(data)}));
    expected.push(...calls);
    offers.push({maker,calls,pieces});
    users.set(maker,{held:hold,keyHash:await fingerprint(key.public),seq:q.seq});
  }
  let pushes=0,signatures=0,checked=0,approvals=0;
  const hash="a".repeat(64);
  const host={version:1,user:f.user,chain:f.q.chain,entered:true,header:{expiry:108n},now:()=>101n,
    keyHashes:new Set([hash]),keyClaim:{verifier:hash,rawData:Uint8Array.from(Buffer.from(f.alice.public,"hex"))},
    owners:new Map([["pit",{origin:"pit",session:f.user,service:f.q.app,revision:1}],
      ["tokens",{origin:"pit",session:f.user,service:99n,revision:1,approve:({transaction})=>{
        ++approvals;assert.deepEqual(transaction.actions,expected);return true;
      }}]]),
    verifiers:new Map([["pit+255",{by:"pit",hash:f.state.policy.checker,verify:async arg=>{
      ++checked;return staticCheck(arg);
    }}]]),pack:encode,wrap:x=>x,
    sign:async bytes=>{++signatures;return Uint8Array.from(Buffer.from(await signLocal(f.alice.private,bytes),"hex"))},
    push:async ({transaction,proofs},id)=>{
      ++pushes;
      await verifyProof(f.alice.public,transaction,hex(proofs[0]));
      const tx=JSON.parse(new TextDecoder().decode(transaction),(_,v)=>
        Array.isArray(v)&&v[0]==="uint"?BigInt(v[1]):
        Array.isArray(v)&&v[0]==="hex"?Uint8Array.from(Buffer.from(v[1],"hex")):v);
      assert.deepEqual(tx.actions,expected);
      for(let i=1;i<proofs.length;i++){
        const claim=tx.claims[i].rawData;
        assert.ok(await staticCheck({claim,proof:proofs[i]}));
        const q=readClaim(claim),live=users.get(q.maker);
        const index=2*i-1;
        assert.equal(tx.actions[index].sender,q.maker);
        if(live.held || live.keyHash!==q.keyHash || live.seq!==q.seq)
          return {id,applied:false,refusal:{cause:"service",actionIndex:index,
            method:"checkAuthSys",text:"authorization refused"}};
      }
      return {id,level:"block",applied:true};
    }};
  const tx=openTransaction(host,"pit"),tokens=tx.join("tokens");
  for(const {maker,calls,pieces} of offers){
    const ref=tx.prove("pit+255",pieces.claim,pieces.proof);
    const act=({method,data})=>({method,data});
    tokens.add(act(calls[0]));tokens.add_as(maker,act(calls[1]),[ref]);
  }
  const ui=await tx.submit().catch(err=>({status:"local refusal",message:err.message}));
  return {ui,pushes,signatures,checked,approvals};
}
for(const count of [1,3,9])test("same host with "+count+" signed offers",async()=>{
  const {ui,pushes,signatures,checked,approvals}=await run({count});
  assert.equal(ui.status,"settled");assert.deepEqual([pushes,signatures,checked,approvals],[1,1,count,count*2]);
});
for(const flag of ["otherKey","hold"])test("node authorization failure returns to the UI: "+flag,async()=>{
  const {ui,pushes,signatures}=await run({[flag]:true});
  assert.deepEqual([pushes,signatures],[1,1]);assert.equal(ui.status,"rejected");
  assert.equal(ui.actionIndex,1);assert.equal(ui.method,"checkAuthSys");
});
test("invalid static proof stops before vault and push",async()=>{
  const {ui,pushes,signatures}=await run({badProof:true});
  assert.equal(ui.status,"local refusal");assert.deepEqual([pushes,signatures],[0,0]);
});
