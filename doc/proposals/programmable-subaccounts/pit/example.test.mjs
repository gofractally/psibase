import test from "node:test";
import assert from "node:assert/strict";
import {fixture,quoteBytes,issue,accept,settle,price,addressKey,makeId} from "./example.mjs";
const half=50000000n;
const balance=(s,id,t)=>s.balances.get(addressKey(id,t));
async function order(f,opts={}) {
  const offer=await issue({...f.q,...opts.terms},opts.issuer??f.maker);
  return accept(offer,opts.actor??f.user,opts.size??half,opts.key??f.alice,
                opts.checker??f.state.policy.checker,opts.serial??1n,opts.edit);
}
async function refused(f,tx,why,now=101n,bill=false) {
  const before=structuredClone(f.state);
  await assert.rejects(settle(f.state,tx,now,bill),why);
  assert.deepEqual(f.state,before);
}
test("quote bytes and inclusive quantity limits",async()=>{
  const f=await fixture();
  const q={...f.q,key:f.maker.public};
  assert.equal(quoteBytes(q).length,220);
  assert.equal(price(q,q.min),20000n);
  assert.equal(price(q,q.max),160000n);
  for(const x of [0n,q.min-1n,q.max+1n]) assert.throws(()=>price(q,x),/quantity/);
  assert.throws(()=>price({...q,den:0n},half),/price/);
  assert.throws(()=>price({...q,den:1n,num:2n**64n-1n},half),/output/);
  assert.equal(price(q,half+1n),100001n);
  assert.equal(price({...q,side:1n},half+1n),100000n);
});
for(const side of [0n,1n]) test("two transfers with maker side "+side, async()=>{
  const f=await fixture();
  const tx=await order(f,{terms:{side}});
  const receipt=await settle(f.state,tx,100n);
  assert.equal(receipt.payer,f.user);
  const sign=side===0n ? 1n : -1n;
  assert.equal(balance(f.state,f.user,1n).value,100000000n+sign*half);
  assert.equal(balance(f.state,f.user,2n).value,200000n-sign*100000n);
  assert.equal(balance(f.state,f.child,1n).value,100000000n-sign*half);
  assert.equal(balance(f.state,f.child,2n).value,200000n+sign*100000n);
  assert.equal(f.state.used.size,1);
  await refused(f,await order(f,{serial:2n,size:f.q.min}),/spent/);
});
test("new quote bytes or transaction bytes require the corresponding proof",async()=>{
  const f=await fixture();
  const t=await order(f);
  const u=structuredClone(t);
  u.quote.end=111n;
  await refused(f,u,/invalid signature/);
  t.actions[0].amount=1n;
  await refused(f,t,/invalid signature/);
  const v=await order(f); v.makerProof="00".repeat(64);
  await refused(f,v,/noncanonical/);
});
test("a taker can sign an invalid template, which the maker still rejects",async()=>{
  const f=await fixture();
  for(const edit of [
    t=>{t.actions[0].amount--;},t=>{t.actions[1].to[0]=f.other;},
    t=>{t.actions[0].flags=2n;},t=>{t.actions[1].terms=3n;},
    t=>{t.actions[1].method="other";},t=>{t.actions[0].memo="unexpected";},
    t=>{t.actions[1].token=5n;},t=>{t.actions.push(t.actions[1]);}
  ]) await refused(f,await order(f,{edit}),/template|root count/);
});
test("reject valid signatures for wrong authority or market",async()=>{
  const f=await fixture();
  await refused(f,await order(f,{issuer:f.carol}),/maker policy/);
  await refused(f,await order(f,{checker:"ff".repeat(32)}),/maker policy/);
  await refused(f,await order(f,{actor:f.other,key:f.carol}),/taker/);
  await refused(f,await order(f,{key:f.carol}),/taker key/);
  for (const terms of [{app:3n},{chain:"ff".repeat(32)},{maker:f.other},{seq:8n},{base:90n},{taker:0n}])
    await refused(f,await order(f,{terms}),/authority|market|taker/);
  f.state.policy.proxy=true;
  await refused(f,await order(f),/market/);
});
test("current chain interval and immutable deadline",async()=>{
  const f=await fixture(), t=await order(f);
  await refused(f,t,/time/,99n);
  await refused(f,t,/time/,110n);
  await refused(f,await order(f,{terms:{end:116n}}),/time/);
  await refused(f,await order(f,{terms:{id:makeId(130n)}}),/time/);
  await settle(f.state,t,109n);
});
test("rename preserves a quote, an auth reset invalidates it",async()=>{
  const f=await fixture(), t=await order(f);
  f.state.policy.label="liquidity";
  const reset=structuredClone(f.state);
  reset.policy.seq+=1n;
  await assert.rejects(settle(reset,t,101n),/authority/);
  await settle(f.state,t,101n);
});
test("soft upgrade can preserve or retire the profile, never an earlier fill",async()=>{
  const f=await fixture(), t=await order(f);
  f.state.policy.publisherBuild=2;
  f.state.policy.acceptFormat=false;
  await refused(f,t,/maker policy/);
  f.state.policy.acceptFormat=true;
  await settle(f.state,t,101n);
  f.state.policy.publisherBuild=3;
  await refused(f,await order(f,{serial:3n,size:20000000n,terms:{num:2n,revision:2n}}),/spent/);
  assert.equal(f.state.policy.seq,2n);
});
test("last leg failure, blocked deposits and final billing failure leave no marker",async()=>{
  const f=await fixture(), t=await order(f);
  balance(f.state,f.child,1n).value=0n;
  await refused(f,t,/insufficient/);
  balance(f.state,f.child,1n).value=half;
  balance(f.state,f.user,1n).terms=3n;
  await refused(f,t,/escrow/);
  balance(f.state,f.user,1n).terms=39n;
  await refused(f,t,/billing/,101n,true);
  await settle(f.state,t,101n);
});
test("two takers race a public, full-size family with different revisions",async()=>{
  const f=await fixture();
  const common={min:half,max:half,taker:0n};
  const a=await order(f,{terms:common});
  const b=await order(f,{terms:{...common,revision:2n},actor:f.other,key:f.carol});
  const result=await Promise.allSettled([settle(f.state,a,101n),settle(f.state,b,101n)]);
  assert.equal(result.filter(r=>r.status==="fulfilled").length,1);
  assert.match(result.find(r=>r.status==="rejected").reason.message,/spent/);
  assert.equal(f.state.used.size,1);
});
test("frozen cross-language wire vector and real statement proof",async()=>{
  const {readFile}=await import("node:fs/promises");
  const frozen=JSON.parse(await readFile(new URL("quote-vector.json",import.meta.url),"utf8"));
  const q=Object.fromEntries(Object.entries(frozen.quote).map(([k,v])=>
    [k,["id","chain","key"].includes(k)?v:BigInt(v)]));
  const bytes=quoteBytes(q);
  assert.equal(Buffer.from(bytes).toString("hex"),frozen.signedStatement);
  assert.equal(Buffer.from(await crypto.subtle.digest("SHA-256",bytes)).toString("hex"),frozen.digest);
  const f=await fixture();
  f.state.policy.key=q.key;
  const tx=await accept({quote:q,proof:frozen.signature},f.user,half,f.alice,f.state.policy.checker);
  assert.equal((await settle(f.state,tx,102n)).quote,100000n);
});
