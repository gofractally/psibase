import { test } from "node:test";
import assert from "node:assert/strict";
import { unifiedDiff, diffText } from "../git-diff.mjs";

test("review separates distant edits and uses output offsets after each change", () => {
  const lines = Array.from({ length: 20 }, (_, i) => String(i + 1) + "\n");
  const changed = lines.slice();
  changed.splice(15, 1);
  changed.splice(2, 0, "new\n", "rows\n");
  const patch = unifiedDiff(lines.join(""), changed.join(""));
  assert.match(patch, /^@@ -1,5 \+1,7 @@\n 1\n 2\n\+new\n\+rows\n 3/m);
  assert.match(patch, /^@@ -13,7 \+15,6 @@\n 13\n 14\n 15\n-16\n 17/m);
  assert(!patch.includes(" 10\n"));
});
test("review preserves final newline, CRLF, empty and absent files", () => {
  assert.equal(
    unifiedDiff("ok\n", "ok"),
    "@@ -1 +1 @@\n-ok\n+ok\n\\ No newline at end of file",
  );
  assert.equal(unifiedDiff(undefined, "a\r\n"), "@@ -0,0 +1 @@\n+a\r");
  assert.equal(unifiedDiff("a\n", undefined), "@@ -1 +0,0 @@\n-a");
  assert.equal(unifiedDiff(undefined, ""), "Empty file added");
  assert.equal(unifiedDiff("", ""), "");
});
test("large changes can be paged without losing lines", () => {
  const old = "a\n".repeat(4000),
    next = "b\n".repeat(4000);
  let out = "";
  while (out.length < unifiedDiff(old, next).length)
    out += diffText("example", old, next, out.length).patch;
  assert.equal(out, unifiedDiff(old, next));
});
