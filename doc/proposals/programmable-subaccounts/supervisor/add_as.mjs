// Client protocol model. No network, SDK or service dependencies.
// Test-only encoding. Production uses PSSZ, the current signing head and block digest.
import { createHash } from "node:crypto";
import { isDeepStrictEqual as same } from "node:util";
const copy=structuredClone;
const ok=(condition,reason)=>{if(!condition)throw Error(reason)};
const account=x=>typeof x==="bigint" && x>0n && x<1n<<64n;
const bytes=x=>x instanceof Uint8Array;
const capacity=64, totalLimit=1<<20;
export const encode=obj=>new TextEncoder().encode(JSON.stringify(obj,(_,v)=>
  typeof v==="bigint"?["uint",v.toString()]:
  bytes(v)?["hex",Buffer.from(v).toString("hex")]:v));
export function ordinary(actions,user){
  ok(actions.length>0 && actions.every(a=>a.sender===user),"single sender only");
}
function eligible(host,by,e){
  const registered=host.verifiers.get(e.service);
  ok(registered && registered.by===by && registered.hash===e.hash &&
     /^[a-f0-9]{64}$/.test(e.hash) && !/^0+$/.test(e.hash) &&
     !host.keyHashes.has(e.hash) && typeof registered.verify==="function","verifier");
  return registered.verify;
}
function result(id,reply){
  if(reply?.id===id && reply.applied===true && ["block","final"].includes(reply.level))
    return {id,status:"settled",level:reply.level};
  if(reply?.id===id && reply.applied===false && reply.refusal){
    const {cause,actionIndex,service,method,text}=reply.refusal;
    return {id,status:"rejected",cause,actionIndex,service,method,
      message:typeof text==="string"?text.slice(0,256):"Transaction refused"};
  }
  return {id,status:"unknown"};
}
// host is a trusted harness. Facades model the caller identities stamped by the broker.
// Only the harness may provide the origin and list of authenticated participants.
export function openTransaction(host,origin){
  const user=host.user, keyClaim=copy(host.keyClaim), chain=host.chain;
  const active=()=>ok(host.version===1 && host.entered && host.user===user &&
      account(user) && host.chain===chain && same(keyClaim,host.keyClaim) &&
      host.keyHashes.has(keyClaim.verifier),"session or capability");
  active();
  const rows=[],evidence=[],index=new Map();
  let sealed=false,total=0;
  const open=()=>{ok(!sealed,"closed");active()};
  function participant(by){
    open();
    const owner=host.owners.get(by);
    ok(owner && owner.session===user && owner.origin===origin,"owner");
    function prove(service,claim,proof){
      open();
      ok(bytes(claim) && claim.length>0 && bytes(proof),"bytes");
      const added=claim.length+proof.length;
      ok(evidence.length<capacity && total+added<=totalLimit,"evidence budget");
      const e={by,service,hash:host.verifiers.get(service)?.hash,claim:copy(claim),proof:copy(proof)};
      eligible(host,by,e);
      const ref=Object.freeze(Object.create(null));
      index.set(ref,evidence.length);evidence.push(e);total+=added;
      return ref;
    }
    function append(action,sender,refs,explicit){
      open();
      ok(rows.length<capacity && account(sender),"action or sender");
      ok(action && Object.keys(action).sort().join(",")==="data,method" &&
         typeof action.method==="string" && action.method && bytes(action.data),"action shape");
      ok(Array.isArray(refs) && (!explicit || refs.length>0) &&
         new Set(refs).size===refs.length && refs.every(r=>index.has(r)),"references");
      rows.push({by,owner,explicit,refs:refs.map(r=>index.get(r)),
        action:{sender,service:owner.service,method:action.method,data:copy(action.data)}});
    }
    return Object.freeze({prove,add:a=>append(a,user,[],false),
      add_as:(sender,a,refs)=>append(a,sender,refs,true)});
  }
  async function submit(){
    open();sealed=true;index.clear();
    ok(rows.length>0,"empty");
    const tx={chain,header:copy(host.header),actions:rows.map(r=>r.action),
      claims:[keyClaim,...evidence.map(e=>({verifier:e.hash,rawData:e.claim}))]};
    const packed=encode(tx), payer=tx.actions[0].sender;
    const grants=[];
    const recheck=()=>{
      active();
      for(const [owner,by,service,revision] of grants)
        ok(host.owners.get(by)===owner && owner.origin===origin && owner.session===user &&
           owner.revision===revision && owner.service===service,"approval revoked");
      for(const e of evidence)eligible(host,e.by,e);
      ok(host.now()<tx.header.expiry,"expired");
    };
    for(const [i,r] of rows.entries()){
      const revision=r.owner.revision;
      // The host treats data and claims as opaque. Owners review the sealed plan.
      ok(await r.owner.approve(copy({transaction:tx,index:i,payer,explicit:r.explicit,
        references:r.refs.map(j=>j+1),evidence}))===true,"consent");
      grants.push([r.owner,r.by,r.action.service,revision]);
    }
    recheck();
    for(const [j,e] of evidence.entries()){
      const verify=eligible(host,e.by,e);
      ok(await verify(copy({transaction:tx,packed,claimIndex:j+1,
        claim:e.claim,proof:e.proof}))===true,"static proof");
    }
    recheck();
    const made=host.pack(copy(tx));
    ok(same(made,packed),"packed bytes");
    const signature=copy(await host.sign(copy(packed)));
    ok(bytes(signature) && signature.length>0,"signature");
    const expected={transaction:packed,proofs:[signature,...evidence.map(e=>e.proof)]};
    const signed=host.wrap(copy(expected));
    ok(same(signed,expected),"signed envelope");
    recheck();
    const id=createHash("sha256").update(packed).digest("hex");
    let reply;
    try {reply=await host.push(copy(signed),id)} catch {}
    return result(id,reply);
  }
  // The broker exposes only the bound participant facade to a joined plugin.
  return Object.freeze({...participant(origin),join:participant,submit,
    drop:()=>{open();sealed=true;index.clear()}});
}
