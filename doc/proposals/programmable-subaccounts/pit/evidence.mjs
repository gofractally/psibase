// Application codec. The generic wallet has no knowledge of this layout.
import {quoteBytes, verifyProof} from "./example.mjs";
const hex=b=>Buffer.from(b).toString("hex");
const join=(...xs)=>new Uint8Array(Buffer.concat(xs));
const hash=async b=>new Uint8Array(await crypto.subtle.digest("SHA-256",b));
const domain=new TextEncoder().encode("psibase/pit/1\0");
export async function encodeOffer({quote,proof}){
  const message=quoteBytes(quote),key=message.slice(155);
  if(!/^[0-9a-f]{128}$/.test(proof))throw Error("signature encoding");
  return {claim:join(message.slice(14,94),message.slice(98,155),await hash(key)),
    proof:join(message.slice(94,98),key,Buffer.from(proof,"hex"))};
}
export async function staticCheck({claim,proof}){
  if(claim.length!==169 || proof.length!==133)return false;
  const key=proof.slice(4,69);
  if(hex(await hash(key))!==hex(claim.slice(137)))return false;
  const message=join(domain,claim.slice(0,80),proof.slice(0,4),claim.slice(80,137),key);
  await verifyProof(hex(key),message,hex(proof.slice(69)));
  return true;
}
// All inputs available to the dynamic policy are in the claim and transaction.
// The policy has no access to peer update order, signature or full public key.
export function readClaim(b){
  if(b.length!==169)throw Error("claim length");
  const d=new DataView(b.buffer,b.byteOffset,b.byteLength);
  const u=i=>d.getBigUint64(i,true),n=i=>BigInt(d.getUint32(i,true));
  return {chain:hex(b.slice(0,32)),app:u(32),maker:u(40),seq:u(48),taker:u(56),
    id:hex(b.slice(64,80)),start:u(80),end:u(88),base:n(96),counter:n(100),
    side:BigInt(b[104]),num:u(105),den:u(113),min:u(121),max:u(129),keyHash:hex(b.slice(137))};
}
