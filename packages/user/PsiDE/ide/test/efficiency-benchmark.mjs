// Run both revisions through the same locked SDK. The reference replay kit
// contains native Cargo binaries, which cannot establish a PsiSDK size baseline.
// node test/efficiency-benchmark.mjs GIVE_RELEASE TICKETS_RELEASE [--baseline]
// No project JavaScript runs. Only the SDK's disposable service VM runs Wasm.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { createRuntime } from "../chain-runtime.mjs";
import { loadSchema, prepareArtifact } from "../sdk/pql/pql-prepare.js";
import { loadPrepared } from "../sdk/pql/pql-prepared.js";
import { PsszSchema } from "../sdk/pql/pssz.js";

const [give, tickets, option, ...extra] = process.argv.slice(2);
assert(give && tickets && tickets !== "--baseline" && !extra.length &&
  (option === undefined || option === "--baseline"),
  "Use GIVE_RELEASE TICKETS_RELEASE [--baseline]. Build both Tickets revisions with the same SDK.");
const baseline = option === "--baseline";
const json = path => JSON.parse(readFileSync(path, "utf8"));
const lock = json(new URL("../sdk/cargo.lock", import.meta.url));
const releaseLock = json(join(tickets, "source/pside.lock"));
assert.deepEqual(releaseLock, lock, "Build Tickets using this SDK's Cargo profile.");
const { implementation } = json(join(tickets, "source/pside.json"));
assert(["rust", "cpp"].includes(implementation), "Expected Rust or C++ Tickets.");
const { steps } = JSON.parse(readFileSync(new URL("../examples/tickets/tests/chain.json",import.meta.url)));
const evidence = JSON.parse(readFileSync(new URL("./tickets-evidence.json", import.meta.url)));
const now=steps[0].actions[0].args.starts;
const run=await createRuntime();
const call=message=>{
  const result=run("chain_live",JSON.stringify({now,...message}));
  assert(result.ok,result.error);
  return result;
};
const sha=b=>createHash("sha256").update(b).digest("hex");
function boot(account, dir) {
  const names=[account,account+"+1",...(account==="tickets"?["verify-tkt"]:[])];
  const modules=names.map(n=>readFileSync(join(dir,"server",n+".wasm")));
  run.stageServices(modules,account);
  const services=modules.map(sha);
  const info=call({op:"boot",seed:false,services,app:account==="tickets"?undefined:account});
  const request=(user,body)=>call({op:"query",service:account,user,path:body?"/pql":"/pql-schema",body:body?Buffer.from(body).toString("hex"):""});
  const schema=loadSchema(Uint8Array.from(Buffer.from(request("alice").body,"hex")));
  const query=(user,text,vars={})=>{
    const plan=loadPrepared(prepareArtifact(schema,text,{}));
    const bytes=plan.request(vars);
    const reply=request(user,bytes);
    assert.equal(reply.status,200);
    const raw=Uint8Array.from(Buffer.from(reply.body,"hex"));
    const result=plan.read(raw);
    assert(!result.errors?.length,JSON.stringify(result.errors));
    const meter=reply.efficiency;
    const q=meter.queries.find(([key])=>key.endsWith(" pql"));
    assert.deepEqual(q.slice(1),[bytes.length,raw.length]);
    return {data:result.data, sizes:{request:bytes.length,reply:raw.length,rowsRead:meter.rows[account+"+1"]?.rowsRead??0}};
  };
  return {query,serviceHashes:info.services.filter(s=>[account,account+"+1"].includes(s.account)).map(s=>s.sha256)};
}
const submit=(user,actions,evidence=[])=>call({op:"submit",user,actions,evidence});
function purchase() {
  const {query,serviceHashes}=boot("tickets",tickets);
  const step=i=>submit(steps[i].as,steps[i].actions,i===19?[evidence[steps[19].actions[0].args.scan]]:[]);
  const created=step(0);
  step(1);
  const sale=step(5);
  const updates=sale.events.filter(e=>e.service==="tickets" && e.kind===0);
  const event=updates.find(e=>e.readers===null);
  const snapshot=readFileSync(new URL("../examples/tickets/client/tickets_node.rs", import.meta.url),"utf8").match(/mod snapshot,[^}]+?query = r#"([^"]+)"/)[1];
  const desk=query("bob",snapshot,{after:0});
  assert.equal(desk.data.desk.events[0].issued,1);
  for(const i of [7,9,10,11]) step(i);
  const entry=step(19);
  const s=sale.efficiency;
  const updateBytes=updates.reduce((n,e)=>n+e.bytes.length/2,0);
  assert.equal(s.uiEvents.tickets[1],updateBytes);
  return {serviceHashes,createArgs:created.efficiency.actions[0][1],
    purchaseArgs:s.actions.reduce((n,[,b])=>n+b,0),transaction:s.transactionBytes,
    issuedUpdate:event.bytes.length/2,allTicketUpdates:updateBytes,desk:desk.sizes,
    admissionArgs:entry.efficiency.actions[0][1],admissionProof:entry.efficiency.proofBytes};
}
function campaigns(){
  const {query,serviceHashes}=boot("give",give);
  const schema=JSON.parse(readFileSync(join(give,"schema/give.json"))).schema;
  const codec=PsszSchema.fromJson(JSON.stringify(schema.types));
  function action(method,args) {
    const packed=codec.type(schema.actions[method].params.value.Type.type).jsonToPssz(JSON.stringify(args));
    return {service:"give",method,bytes:Buffer.from(packed).toString("hex")};
  }
  const create=action("create",{title:"Garden",story:"X".repeat(2000),goal:5000});
  let last;
  for(let i=1;i<=64;++i)last=submit(i===1?"alice":"bob",[create]);
  const full="query {desk {precision campaigns {id owner title story goal raised closed} receipts {id campaign donor amount}}}";
  const summary="query($before:Int!,$mine:Boolean!,$id:Int!) {desk(before:$before,mine:$mine,id:$id) {precision campaigns {id owner title goal raised closed}}}";
  const vars={before:0,mine:false,id:0};
  const list=query("alice",baseline?full:summary,vars);
  assert.equal(list.data.desk.campaigns.length,64);
  const same=query("alice",baseline?full:full.replace("title story","title"));
  const next=submit("bob",[create]);
  const owner=query("alice",baseline?full:summary,{...vars,mine:true}).data.desk.campaigns;
  const retained=owner.some(x=>x.id===1);
  assert.equal(retained,!baseline);
  if(!baseline){
    assert.equal(query("bob","query($id:Int!){story(id:$id)}",{id:1}).data.story.length,2000);
    assert.equal(query("bob",summary,{...vars,before:2}).data.desk.campaigns[0].id,1);
  }
  const own=user=>({trustee:user,beneficiary:user,kind:0,tag:"0"});
  const gift=submit("bob",[{service:"tokens",method:"transfer",args:{token_id:1,from:own("bob"),to:own("alice"),amount:{value:100},memo:"Campaign 1",flags:0,terms:0,data:""}},action("donate",{campaign:1,amount:100})]);
  const storage=gift.efficiency.rows.give;
  const close=submit("alice",[action("close",{campaign:1})]);
  return {serviceHashes,createArgs:last.efficiency.actions[0][1],createEvent:next.efficiency.uiEvents.give[1],
    overview:list.sizes,withReceipts:same.sizes,ownerFoundAfter65:retained,donationArgs:gift.efficiency.actions,
    donationEvent:gift.efficiency.uiEvents.give[1],donationStorage:storage,
    closeWriteBytes:close.efficiency.rows.give.writeBytes};
}
const modules = Object.fromEntries(["tickets", "tickets+1", "verify-tkt"].map(name => {
  const bytes = readFileSync(join(tickets, "server", name + ".wasm"));
  return [name, { rawBytes: bytes.length, sha256: sha(bytes) }];
}));
console.log(JSON.stringify({baseline,build:{sdk:lock.sdk,implementation,modules},tickets:purchase(),funding:campaigns()},null,2));
