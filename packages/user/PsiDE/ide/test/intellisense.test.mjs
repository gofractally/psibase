import test from "node:test";
import assert from "node:assert/strict";
import { renameFiles } from "../intellisense.mjs";

const source = s => new TextEncoder().encode(s);
const text = file => new TextDecoder("utf-8", {ignoreBOM:true}).decode(file);

test("local rename preserves a BOM, mixed line endings, and UTF-16 offsets", () => {
  const raw = "\uFEFF// 🍎\r\nexport let total = 1;\ntotal++;\r\n";
  const view = raw.slice(1).replaceAll("\r\n","\n");
  const files = new Map([["src/count.ts", source(raw)], ["src/main.mts", source("c.total;")]]);
  const edit = (path,offset) => ({path, offset, length:5, text:"count"});
  const changes = renameFiles(files, [
    edit("src/count.ts",view.indexOf("total")),
    edit("src/main.mts",2),
    edit("src/count.ts",view.lastIndexOf("total")),
  ]);
  assert.equal(text(changes.get("src/count.ts")),raw.replaceAll("total","count"));
  assert.equal(text(changes.get("src/main.mts")),"c.count;");
  assert.equal(text(files.get("src/count.ts")),raw);
});

test("a bad span, incomplete file set, or dependency leaves every original intact", () => {
  const files = new Map([["src/count.ts",source("let total = 1;")],["deps/client.ts",source("total")]]);
  const change = {path:"src/count.ts",offset:4,length:5,text:"cost"};
  for (const invalid of [
    {offset:-1}, {offset:100}, {length:0}, {length:200}, {offset:3}, {path:"unknown.ts"},
    {path:"deps/client.ts",offset:0}, {text:"a\nb"},
  ]) {
    assert.throws(()=>renameFiles(files,[change,{...change,...invalid}]));
    assert.equal(text(files.get("src/count.ts")),"let total = 1;");
    assert.equal(text(files.get("deps/client.ts")),"total");
  }
});
