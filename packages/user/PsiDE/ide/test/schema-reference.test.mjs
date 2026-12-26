import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { pairDocumentation } from "../developer.mjs";
import { releaseMethods } from "../developer-reader.mjs";

const json = v => new TextEncoder().encode(JSON.stringify(v));
const origin = "schema/client-api.json";
const sample = json({methods:[{name:"open",interface:"demo",args:[{name:"id",type:"u32"}],result:"String"}]});
const sha256 = createHash("sha256").update(sample).digest("hex");
function release(bytes = sample, digest = sha256) {
  const entries = {
    "Client/demo/open": {
      description:"Read an item", params:{id:"The item number."}, returns:"Its label.",
      example:'{"id":1}', signature:"ignore()", result:"bool",
    },
    "Client/demo/delete": {description:"Not a declared operation."},
  };
  return {
    account:"demo", schemas:[origin], files:new Map([[origin,bytes]]),
    source:new Map([["docs/api-reference.json",json({
      format:"psibase.explorer",version:1,schemas:{[origin]:{sha256:digest,entries}},
    })]]),
  };
}

test("only matching documentation augments the actual client ABI", async () => {
  const methods = releaseMethods(await pairDocumentation(release()));
  assert.equal(methods.length,1);
  const [method] = methods;
  assert.equal(method.signature,"open(id: u32) → String");
  assert.equal(method.description,"Read an item");
  assert.equal(method.parameters[0].description,"The item number.");
  assert.equal(method.returns,"Its label.");
  assert.equal(method.example,'{"id":1}');
});

test("stale or malformed notes leave a readable wire interface", async () => {
  const invalid = release();
  invalid.source.set("docs/api-reference.json",new Uint8Array([255]));
  for (const data of [invalid,release(sample,"0".repeat(64))]) {
    const [item] = releaseMethods(await pairDocumentation(data));
    assert.equal(item.description,"");
    assert.equal(item.parameters[0].type,"u32");
    assert.equal(item.example,"");
  }
});
