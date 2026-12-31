import test from "node:test";
import assert from "node:assert/strict";
import {openTransaction,encode,ordinary} from "./add_as.mjs";

const u=1n,b=2n,c=3n, data=n=>Uint8Array.of(n), A=i=>({method:"method"+i,data:data(i)});
function make(){
  const approvals=[],checks=[],pushed=[],signed=[];
  const owner=service=>({service,origin:"first",session:u,revision:1,
    approve:request=>{approvals.push(request);return true}});
  const verifier=(by,char)=>({by,hash:char.repeat(64),verify:input=>{
    checks.push(input);return input.proof[0]===input.claim[0];
  }});
  const host={chain:"test",version:1,user:u,entered:true,now:()=>100,header:{expiry:108},
    keyClaim:{verifier:"f".repeat(64),rawData:data(5)},keyHashes:new Set(["f".repeat(64)]),
    owners:new Map([["first",owner(11n)],["second",owner(12n)]]),
    verifiers:new Map([["v",verifier("first","1")],["w",verifier("second","2")]]),
    pack:encode,sign:body=>{signed.push(body);return data(55)},wrap:x=>x,
    push:(body,id)=>{pushed.push(body);return {id,level:"block",applied:true}}};
  const tx=openTransaction(host,"first");
  return {host,tx,approvals,checks,pushed,signed,ref:(v=9)=>tx.prove("v",data(v),data(v))};
}
test("five actions, three senders, two services, repeated and shared references",async()=>{
  const {tx,ref,approvals,checks,pushed,signed}=make(),joined=tx.join("second");
  const x=ref(),y=joined.prove("w",data(22),data(22));
  tx.add(A(1));tx.add_as(b,A(2),[x]);joined.add_as(c,A(3),[x,y]);
  tx.add_as(b,A(4),[x]);joined.add(A(5));
  assert.equal((await tx.submit()).status,"settled");
  assert.deepEqual(approvals.map(a=>a.index),[0,1,2,3,4]);
  assert.deepEqual(approvals.map(a=>a.references),[[],[1],[1,2],[1],[]]);
  assert.deepEqual(checks.map(p=>p.claimIndex),[1,2]);
  assert.deepEqual(checks[0].transaction.actions.map(x=>x.sender),[u,b,c,b,u]);
  assert.deepEqual(checks[0].transaction.actions.map(x=>x.service),[11n,11n,12n,11n,12n]);
  assert.equal(signed.length,1);assert.equal(pushed.length,1);
  assert.deepEqual(pushed[0].transaction,signed[0]);assert.deepEqual(checks[1].packed,signed[0]);
  assert.deepEqual(pushed[0].proofs,[data(55),data(9),data(22)]);
  assert.ok(!new TextDecoder().decode(signed[0]).includes("references"));
});
test("explicit first and only sender determines payer, no user switch",async()=>{
  const {tx,ref,host,approvals}=make();tx.add_as(b,A(1),[ref()]);await tx.submit();
  assert.equal(approvals[0].payer,b);assert.equal(host.user,u);
});
test("local only, no evidence",async()=>{
  const {tx,checks,signed}=make();tx.add(A(1));await tx.submit();
  assert.equal(checks.length,0);assert.equal(signed.length,1);
});
test("legacy route rejects a foreign sender",()=>{
  ordinary([{sender:u}],u);assert.throws(()=>ordinary([{sender:b}],u));
});
test("explicit sender can also be the wallet user",async()=>{
  const {tx,ref,approvals}=make();tx.add_as(u,A(1),[ref()]);await tx.submit();
  assert.equal(approvals[0].explicit,true);
});
test("64 actions by 64 senders, 64 independent proofs",async()=>{
  const {tx,ref,checks}=make();
  for(let i=1;i<=64;++i)tx.add_as(BigInt(i),A(i),[ref(i)]);
  assert.throws(()=>tx.add(A(65)));assert.throws(()=>ref(65));
  await tx.submit();assert.equal(checks.length,64);
});
test("one evidence entry may support all actions",async()=>{
  const {tx,ref,checks}=make(),r=ref();
  for(let i=1;i<=64;++i)tx.add_as(BigInt(i),A(i),[r]);
  await tx.submit();assert.equal(checks.length,1);
});
for(const length of [64,65,220,65537,1048575])test("claim size uses total budget: "+length,async()=>{
  const {tx,checks}=make();
  tx.add_as(b,A(0),[tx.prove("v",new Uint8Array(length),data(0))]);
  await tx.submit();assert.equal(checks[0].claim.length,length);
});
test("combined bytes bounded across claims and proofs",()=>{
  const {tx,ref}=make();ref();
  assert.throws(()=>tx.prove("v",new Uint8Array(1048574),data(0)),/budget/);
});
test("input arrays are copied at attachment and append",async()=>{
  const {tx,checks}=make(),a=A(8),x=data(4),proof=data(4);
  tx.add_as(b,a,[tx.prove("v",x,proof)]);
  x[0]=0;proof[0]=0;a.data[0]=0;
  await tx.submit();assert.equal(checks[0].claim[0],4);assert.equal(checks[0].transaction.actions[0].data[0],8);
});
for(const [name,attempt] of Object.entries({
  missing:({tx})=>tx.add_as(b,A(1),[]),
  forged:({tx})=>tx.add_as(b,A(1),[{}]),
  duplicate:({tx,ref})=>{const x=ref();tx.add_as(b,A(1),[x,x])},
  foreign:({tx})=>tx.add_as(b,A(1),[make().ref()]),
  invalid:({tx,ref})=>tx.add_as(0n,A(1),[ref()]),
  overflow:({tx,ref})=>tx.add_as(1n<<64n,A(1),[ref()]),
  number:({tx,ref})=>tx.add_as(2,A(1),[ref()]),
  sender:({tx})=>tx.add({...A(1),sender:b}),
  service:({tx})=>tx.add({...A(1),service:40n}),
  wrongPlugin:({tx})=>tx.prove("w",data(1),data(1)),
  keyChecker:({host,ref})=>{host.verifiers.get("v").hash="f".repeat(64);ref()},
  unknownJoiner:({tx})=>tx.join("other"),
  closed:({tx})=>{tx.drop();tx.add(A(0))},
  unsupported:({host,tx})=>{host.version=0;tx.add(A(1))}
}))test("construction rejects "+name,()=>{
  const m=make();assert.throws(()=>attempt(m));assert.equal(m.signed.length,0);
});
for(const [name,alter] of Object.entries({
  consent:m=>m.host.owners.get("first").approve=()=>false,
  unreferencedBadProof:m=>m.tx.prove("v",data(2),data(1)),
  staticRefusal:m=>m.host.verifiers.get("v").verify=()=>false,
  verifierTrap:m=>m.host.verifiers.get("v").verify=()=>{throw Error("trap")},
  changedHash:m=>m.host.verifiers.get("v").hash="3".repeat(64),
  expired:m=>m.host.now=()=>109,
  revoked:m=>m.host.verifiers.get("v").verify=()=>{m.host.owners.get("first").revision++;return true},
  signout:m=>m.host.entered=false,
  editedBody:m=>m.host.pack=()=>data(0)
}))test("no signing on "+name,async()=>{
  const m=make();m.tx.add_as(b,A(1),[m.ref()]);alter(m);
  await assert.rejects(m.tx.submit());assert.equal(m.signed.length,0);assert.equal(m.pushed.length,0);
});
test("seal blocks edits and duplicate submits during async approval",async()=>{
  const {tx,signed}=make();tx.add(A(1));const pending=tx.submit();
  assert.throws(()=>tx.add(A(2)));await assert.rejects(tx.submit());await pending;assert.equal(signed.length,1);
});
for(const kind of ["signature","proof","transaction","session"])test("no push on late change to "+kind,async()=>{
  const {host,tx,ref,pushed,signed}=make();tx.add_as(b,A(2),[ref()]);
  host.wrap=x=>{if(kind==="session")host.entered=false;
    else if(kind==="transaction")x.transaction[0]^=1;
    else x.proofs[kind==="proof"?1:0][0]^=1;return x};
  await assert.rejects(tx.submit());assert.equal(pushed.length,0);assert.equal(signed.length,1);
});
for(const [name,reply] of Object.entries({timeout:()=>{throw Error("offline")},
  provisional:(_,id)=>({id,applied:true,level:"speculative"}),
  mismatch:()=>({id:"other",applied:false,refusal:{}})}))
test("report uncertainty without resubmission: "+name,async()=>{
  const {tx,host,signed}=make();tx.add(A(1));host.push=reply;
  assert.equal((await tx.submit()).status,"unknown");await assert.rejects(tx.submit());assert.equal(signed.length,1);
});
test("node refusal reaches the caller with the failed action",async()=>{
  const {tx,host,ref,signed}=make();tx.add(A(0));tx.add_as(c,A(1),[ref()]);
  host.push=(_,id)=>({id,applied:false,refusal:{actionIndex:1,method:"checkAuthSys",
      cause:"service",text:"authorization refused",bytes:"private"}});
  const out=await tx.submit();assert.equal(out.status,"rejected");
  assert.equal(out.actionIndex,1);assert.equal(out.method,"checkAuthSys");
  assert.ok(!("bytes" in out));assert.equal(signed.length,1);
});
