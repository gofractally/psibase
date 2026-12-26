import { test } from "node:test";
import assert from "node:assert/strict";
import { home, readTree } from "../host.mjs";
import { createProject } from "../project.mjs";
import { checkTypes, languageSession } from "../typecheck.mjs";
import { clientTypes } from "../typed-interfaces.mjs";
import { buildWithArtifacts, verify } from "../verify.mjs";

const bytes = s => new TextEncoder().encode(s);

test("a strict template rejects a type error even when the JavaScript would be identical", async () => {
  const project=await createProject("sample", "react");
  const entry=JSON.parse(new TextDecoder().decode(project.get("pside.json"))).entry;
  const reference=await buildWithArtifacts(project);
  const body=new TextDecoder().decode(project.get(entry));
  project.set(entry,bytes(body+'\nconst wrong: string = 1;\n'));
  await assert.rejects(buildWithArtifacts(project),/TS2322/);
  const check=await verify(project,reference.files);
  assert.equal(check.ok,false);
  assert.match(JSON.stringify(check.errors),/TS2322/);
});

test("an agent sees the pinned token service and cannot omit payment details",async()=>{
  const project=await readTree(home+"/examples/tickets");
  const path="ui/payment.ts";
  // Use the real SDK contract, without executing a plugin or sending a transaction.
  project.set("pside.json",bytes(JSON.stringify({entry:path,typescript:"strict"})));
  const program = `import type { Service, Address, Quantity } from "@psibase/tokens";
export function pay(tokens: Pick<Service,"transfer">, from: Address, to: Address, amount: Quantity) {
  return tokens.transfer({token_id: 1, from, to, amount, memo: "Ticket", data: new Uint8Array(), flags: 0, terms: 0});
}`;
  for(const key of [...project.keys()])if(key.startsWith("ui/"))project.delete(key);
  project.set(path,bytes(program));
  const language=await languageSession(project);
  const diagnostics=()=>language.query({kind:"diagnostics",path}).items;
  assert.deepEqual(diagnostics(),[]);
  const quick=language.query({kind:"hover",path,offset:program.indexOf(".transfer")+2});
  assert.match(quick.items[0].text,/amount: Quantity/);
  language.update(path,program.replace("token_id: 1, ",""));
  assert.match(diagnostics()[0].text,/token_id/);
  language.update(path,program.replace("to, amount,","to, amount: 1.5,"));
  assert.match(diagnostics()[0].text,/Quantity/);
  language.update(path,program);
  assert.deepEqual(diagnostics(),[]);
});

test("client declarations reject invalid wire names and compare with the built plugin",async()=>{
  const schema={methods:[{name:"add",args:[{name:"name",type:"String"}],result:"bool"}]};
  const project=new Map([
    ["pside.json",bytes(JSON.stringify({entry:"ui/test.ts",selfHost:{app:"demo"}}))],
    ["deps/demo/client-api.json",bytes(JSON.stringify(schema))],
    ["ui/test.ts",bytes('import type {Methods} from "@psibase/demo"; const a: Methods["add"]["args"] = {name: 2};')],
  ]);
  const checked=await checkTypes(project);
  assert.match(checked.message,/TS2322/);
  assert.throws(()=>clientTypes({methods:[{name:"bad();",args:[],result:"bool"}]}),/identifier/);
  schema.methods[0].result="String";
  await assert.rejects(checkTypes(project,new Map([["schema/client-api.json",bytes(JSON.stringify(schema))]])),/differs/);
});
