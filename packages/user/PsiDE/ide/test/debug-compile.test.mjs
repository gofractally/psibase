// Run against a prepared PsiDE SDK.
import assert from "node:assert/strict";
import test from "node:test";
import { createProject } from "../project.mjs";
import { compileDebug, debugTargets } from "../debug-compile.mjs";
import { compileCpp } from "../cpp.mjs";
import { compileRust } from "../rust.mjs";

for (const [lang, extension, compile] of [
  ["rust", "rs", compileRust],
  ["cpp", "cpp", compileCpp],
]) {
  test(lang + " emits DWARF only for debug builds with the real project filename", async () => {
    const project = await createProject("my-7-app", lang);
    const path = "services/my_7_app." + extension;
    const code = new TextDecoder().decode(project.get(path));
    const before = await compile(code);
    const [entry] = debugTargets(project);
    assert.equal(entry.source, path);
    assert.equal(entry.target, "site/tables.wasm");
    await assert.rejects(compileDebug(project, { target: "none" }), /No matching/);
    const debug = await compileDebug(project, { target: path });
    const { module, instance } = await WebAssembly.instantiate(debug.wasm);
    const sections = WebAssembly.Module.customSections;
    assert.ok(sections(module, ".debug_info")[0].byteLength);
    const lines = new TextDecoder().decode(sections(module, ".debug_line")[0]);
    assert.ok(lines.includes("my_7_app." + extension));
    assert.equal(instance.exports.tables(13, 6), 3);
    assert.equal(instance.exports.tables(7, 0), 0);
    const after = await compile(code);
    assert.deepEqual(before, after);
    assert.equal(sections(await WebAssembly.compile(after), ".debug_info").length, 0);
  });
}
