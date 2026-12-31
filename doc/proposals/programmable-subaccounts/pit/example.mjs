// Executable app example for browsers and Node with WebCrypto.
// The quote has the PIT.md wire layout. The test transaction and ledger are
// intentionally local substitutes for the SDK transaction and service storage.
const utf8 = new TextEncoder();
const domain = utf8.encode("psibase/pit/1\0");
const curve = {name:"ECDSA",namedCurve:"P-256"};
const algorithm = {name:"ECDSA", hash:"SHA-256"};
const order = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
const U64 = 0xffffffffffffffffn;
function requireThat(ok,message) { if(!ok) throw new Error(message); }
const hex = x => Array.from(x,b=>b.toString(16).padStart(2,"0")).join("");
function unhex(x,n) {
  requireThat(typeof x==="string" && x.length===n*2 && /^[a-f0-9]+$/.test(x),"bad hex");
  return Uint8Array.from(x.match(/../g), b=>parseInt(b,16));
}
function u(n,b=8) {
  requireThat(typeof n==="bigint" && n>=0n && n<1n<<BigInt(8*b),"integer out of range");
  return Uint8Array.from({length:b},(_,i)=>Number(n>>BigInt(8*i)&255n));
}
function concat(...all) {
  const out=new Uint8Array(all.reduce((n,a)=>n+a.length,0));
  let i=0;
  for(const x of all) {out.set(x,i); i+=x.length;}
  return out;
}
export async function createKey() {
  const pair=await crypto.subtle.generateKey(curve,false,["sign","verify"]);
  return {public:hex(new Uint8Array(await crypto.subtle.exportKey("raw",pair.publicKey))),private:pair.privateKey};
}
async function sign(key,bytes) {
  const raw=new Uint8Array(await crypto.subtle.sign(algorithm,key,bytes));
  const s=BigInt("0x"+hex(raw.slice(32)));
  if(s>order/2n) raw.set(u(order-s,32).reverse(),32);
  return hex(raw);
}
async function verify(publicKey,bytes,proof) {
  const sig=unhex(proof,64);
  const s=BigInt("0x"+proof.slice(64));
  requireThat(s>0n && s<=order/2n,"noncanonical signature");
  const raw=unhex(publicKey,65);
  requireThat(raw[0]===4,"public key");
  const key=await crypto.subtle.importKey("raw",raw,curve,false,["verify"]);
  requireThat(await crypto.subtle.verify(algorithm,key,sig,bytes),"invalid signature");
}
export function quoteBytes(q) {
  return concat(domain,unhex(q.chain,32),u(q.app),u(q.maker),u(q.seq),u(q.taker),
    unhex(q.id,16),u(q.revision,4),u(q.start),u(q.end),u(q.base,4),u(q.counter,4),
    u(q.side,1),u(q.num),u(q.den),u(q.min),u(q.max),unhex(q.key,65));
}
export async function issue(q,issuer) {
  const quote={...q,key:issuer.public};
  return {quote,proof:await sign(issuer.private,quoteBytes(quote))};
}
function horizon(q) {return new DataView(unhex(q.id,16).buffer).getBigUint64(0,true);}
export function makeId(deadline) {
  return hex(concat(u(deadline),crypto.getRandomValues(new Uint8Array(8))));
}
export function price(q,base) {
  requireThat(q.side===0n || q.side===1n,"unknown side");
  requireThat(q.min>0n && q.min<=base && base<=q.max && q.max<=U64,"quantity");
  requireThat(q.num>0n && q.den>0n && q.num<=U64 && q.den<=U64,"price");
  const product=base*q.num;
  const result=product/q.den + (q.side===0n && product%q.den!==0n ? 1n : 0n);
  requireThat(result>0n && result<=U64,"output");
  return result;
}
const addr=who=>[who,who,16n,0n];
function leg(sender,to,token,amount) {
  return {sender,service:"tokens",method:"transfer",token,from:addr(sender),to:addr(to),
          amount,memo:"",data:"",flags:0n,terms:39n};
}
function actions(q,taker,size) {
  const pay=price(q,size);
  return q.side===0n
    ? [leg(taker,q.maker,q.counter,pay),leg(q.maker,taker,q.base,size)]
    : [leg(taker,q.maker,q.base,size),leg(q.maker,taker,q.counter,pay)];
}
// Test transport only. Fixed domain and typed BigInt rendering prevent accidental
// reuse as ordinary Psibase transaction signing bytes.
function localBytes(input) {
  return utf8.encode("pit-local-test-only\0"+JSON.stringify(input,(_,x)=>
    typeof x==="bigint" ? ["uint",x.toString()] : x));
}
function body(tx) {
  return localBytes([tx.serial,tx.takerKey,tx.checker,hex(quoteBytes(tx.quote)),tx.actions]);
}
export async function accept(offer,taker,size,key,checker,serial=1n,edit=()=>{}) {
  const tx={serial,takerKey:key.public,checker,quote:offer.quote,makerProof:offer.proof,
            actions:actions(offer.quote,taker,size)};
  edit(tx); // Test hook allows a taker to sign an off-template transaction.
  tx.takerProof=await sign(key.private,body(tx));
  return tx;
}
export const addressKey=(id,token)=>id+"/"+token;
const spentKey=q=>[q.chain,q.app,q.maker,q.seq,q.id].join("/");
function checkRoute(accounts,leg) {
  const src=accounts.get(addressKey(leg.sender,leg.token));
  const dst=accounts.get(addressKey(leg.to[0],leg.token));
  requireThat(src?.terms===39n && dst?.terms===39n && !src.frozen && !dst.frozen,"escrow");
  requireThat(src.value>=leg.amount && leg.amount>0n,"insufficient");
  requireThat(dst.value+leg.amount<=U64,"overflow");
  return {src,dst};
}
function transfer(accounts,leg) {
  const {src,dst}=checkRoute(accounts,leg);
  src.value-=leg.amount;
  dst.value+=leg.amount;
}
// Live maker policy. Called only in the node-side settlement model.
function checkOffer(state,tx,now) {
  const q=tx.quote;
  requireThat(tx.actions.length===2,"root count");
  const user=tx.actions[0].sender;
  const {policy:p}=state;
  requireThat(state.users.get(user)===tx.takerKey,"taker key");
  requireThat(tx.checker===p.checker && q.key===p.key && p.acceptFormat,"maker policy");
  requireThat(q.chain===p.chain && q.app===p.app && q.maker===p.child && q.seq===p.seq &&
              (q.maker&255n)!==0n && !p.held && !p.asParent,"authority");
  requireThat(user!==0n && user!==q.maker &&
              (q.taker===0n ? q.min===q.max : q.taker===user),"taker");
  requireThat(q.base===p.base && q.counter===p.counter && q.base!==q.counter && !p.proxy,"market");
  requireThat(q.start<=now && now<q.end && q.end<=horizon(q) && horizon(q)-q.start<=15n,"time");
  const size=tx.actions[q.side===0n?1:0].amount;
  const expected=actions(q,user,size);
  for(let i=0;i<2;i++){
    const leg=tx.actions[i], want=expected[i];
    requireThat(Object.keys(leg).length===Object.keys(want).length &&
      Object.keys(want).every(k=>Array.isArray(want[k]) ?
        Array.isArray(leg[k]) && leg[k].length===4 && want[k].every((v,j)=>leg[k][j]===v) :
        leg[k]===want[k]),"template");
  }
  requireThat(!state.used.has(spentKey(q)),"spent");
  return size;
}
// A single writer orders candidates. Each trial uses an isolated snapshot.
// All async work completes before the synchronous state read and commit.
export async function settle(state,candidate,now,failBilling=false) {
  const tx=structuredClone(candidate);
  const q=tx.quote;
  requireThat(tx.actions.length===2,"root count");
  const user=tx.actions[0].sender;
  await verify(q.key,quoteBytes(q),tx.makerProof);
  await verify(tx.takerKey,body(tx),tx.takerProof);
  const size=checkOffer(state,tx,now);
  const balances=structuredClone(state.balances), used=new Map(state.used);
  transfer(balances,tx.actions[0]);
  const k=spentKey(q);
  requireThat(!used.has(k),"spent");
  used.set(k,horizon(q));
  transfer(balances,tx.actions[1]);
  requireThat(!failBilling,"billing");
  Object.assign(state,{balances,used});
  return {payer:user,base:size,quote:price(q,size),id:q.id};
}
export async function fixture() {
  const maker=await createKey(),alice=await createKey(),carol=await createKey();
  const child=0x5c5dc00000000002n, user=0x09178f0000000000n, other=0x4af8ec0000000000n;
  const policy={key:maker.public,checker:"22".repeat(32),chain:"11".repeat(32),
    app:0x6264400000000000n,child,seq:2n,asParent:false,acceptFormat:true,base:1n,counter:2n,proxy:false};
  const q={chain:policy.chain,app:policy.app,maker:child,seq:policy.seq,taker:user,
           id:makeId(115n),revision:1n,start:100n,end:110n,base:1n,counter:2n,side:0n,
           num:1n,den:500n,min:10000000n,max:80000000n};
  const state={policy,users:new Map([[user,alice.public],[other,carol.public]]),
    balances:new Map(),used:new Map()};
  for (const a of [child,user,other]) for(const t of [1n,2n])
    state.balances.set(addressKey(a,t),{value:t===1n?100000000n:200000n,terms:39n});
  return {state,q,maker,alice,carol,user,other,child};
}

// Shared with the isolated wallet model. Both callers use the same quote encoding.
export { actions as transferPair, sign as signLocal, verify as verifyProof, horizon };
