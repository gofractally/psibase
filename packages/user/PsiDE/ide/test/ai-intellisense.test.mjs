import assert from "node:assert/strict";
import test from "node:test";
import { inspectDraft } from "../ai-check.mjs";
import { functionReply, languageQuery, providerTools } from "../ai-tools.mjs";
import { agentContext, runAgent, workspaceIndex } from "../ai-workspace.mjs";

const encode = value => new TextEncoder().encode(value);
const path = "ui/main.ts";
const main = 'import { amount } from "./value";\r\nconst sum = amount + 1;\n';
const source = new Map([
  ["pside.json", encode(JSON.stringify({ name:"demo", entry:path }))],
  [path, encode(main)],
  ["ui/value.ts", encode("export const amount: number = 8;\n")],
]);
const position = {path, line:2, column:13};

test("provider calls and raw model replies share checked TypeScript positions", () => {
  for (const text of ["", "You are a developer in PsiDE. Browser preview available. Test chain available."]) {
    const tools = providerTools(text);
    const reply = functionReply("intellisense", JSON.stringify({...position, kind:"definition"}), tools);
    assert.deepEqual(JSON.parse(reply), {tool:"intellisense",...position,kind:"definition"});
    assert.equal(functionReply("intellisense", JSON.stringify({kind:"write", path}), tools), undefined);
    assert.equal(functionReply("intellisense", JSON.stringify({kind:"rename", path, patch:"bad"}), tools), undefined);
  }
  const valid = languageQuery(source, {...position,kind:"hover"});
  assert.equal(valid.offset, main.lastIndexOf("amount"));
  assert.equal(languageQuery(source, {kind:"diagnostics", path}).offset, 0);
  for (const params of [
    {path:"../outside.ts"}, {path:"credentials.ts"}, {path:"item.json"},
    {line:0}, {line:999}, {column:100}, {offset:1}, {newName:"other"},
  ]) assert.throws(() => languageQuery(source, {...position,kind:"hover",...params}));
});

test("agent can follow references and preview a rename without writing the draft", async () => {
  const index = await workspaceIndex();
  const requests = [
    {tool:"intellisense",kind:"definition",...position},
    {tool:"intellisense",kind:"rename",path:"ui/value.ts",offset:13,newName:"quantity"},
    {tool:"answer",message:"Reviewed the changes."},
  ];
  const result = await runAgent({
    tree:source, index, context:agentContext(source,"Preview the rename",index),
    signal:new AbortController().signal,
    stage() { assert.fail("Inspection modified source"); },
    progress() {},
    ask: async () => JSON.stringify(requests.shift()),
    check: inspectDraft,
  });
  assert.equal(result.tree, source);
  assert.equal(result.events.length, 2);
  const [definition, rename] = result.events.map(event=>JSON.parse(event.result));
  assert.equal(definition.items[0].path,"ui/value.ts");
  assert(rename.items.some(item=>item.path===path && item.text==="quantity"));
  assert(rename.items.some(item=>item.path==="ui/value.ts" && item.text==="quantity"));
  assert.equal(new TextDecoder().decode(source.get(path)), main);
});

test("agent diagnostics and completions follow current typed API inputs", async () => {
  const files = new Map(source);
  const text = 'import type { Client } from "@psibase/example";\ndeclare const client: Client;\nclient.read(42);';
  files.set(path,encode(text));
  files.set("deps/example/client-api.json",encode(JSON.stringify({
    methods:[{name:"read",args:[{name:"id",type:"String"}],result:"bool"}],
  })));
  const run = intellisense => inspectDraft(files,{intellisense:{path,...intellisense}});
  const diagnostics = await run({kind:"diagnostics"});
  assert.match(diagnostics.items[0].text,/TS2345/);
  const completions = await run({kind:"completions",offset:text.indexOf(".read")+1});
  assert(completions.items.some(item=>item.text==="read"));
  const hover = await run({kind:"hover",offset:text.indexOf(".read")+1});
  assert.match(hover.items[0].text,/read\(id: string\).*Promise<boolean>/);
  files.set(path,encode(text.replace("42",'"42"')));
  assert.deepEqual((await run({kind:"diagnostics"})).items,[]);
});
