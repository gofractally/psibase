import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, mkdirSync, rmSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
const root = "../";
const { loadLocalGit, saveLocalGit } = await import(root + "ai-git-cli.mjs");
const { commit, importGit, checkout, bundle } = await import(root + "git.mjs");
const { validateFiles } = await import(root + "github.mjs");
const bytes = (s:string) => new TextEncoder().encode(s);
async function refuses(work: () => unknown, expected?: RegExp) {
  try { await work(); }
  catch(e) { if (expected) assert.match(String(e), expected); return; }
  throw Error("Invalid input was accepted");
}

test("a local shallow clone stops only at its explicit boundary and preserves commit bytes", async () => {
  const dir = mkdtempSync(join(tmpdir(),"shallow-"));
  try {
    const files = new Map([["file.ts",bytes("export const value = 1;")]]);
    const first = await commit(files, null, "first");
    files.set("file.ts", bytes("export const value = 2;"));
    const tip = await commit(files, first, "second");
    await saveLocalGit(dir,tip);
    rmSync(join(dir, ".git", "objects", first.head.slice(0,2),first.head.slice(2)));
    await refuses(()=>loadLocalGit(dir));
    const path=join(dir,".git","shallow");
    writeFileSync(path, "missing\n");
    await refuses(()=>loadLocalGit(dir), /boundary/);
    writeFileSync(path,tip.head+"\n");
    const repo=await loadLocalGit(dir);
    assert.equal(repo.history.length,1);
    assert.deepEqual(repo.commits.get(tip.head).parents,[first.head]);
    assert.deepEqual(repo.objects.get(tip.head).bytes,tip.objects.get(tip.head).bytes);
    assert.deepEqual(await checkout(repo),files);
    await refuses(()=>bundle(repo), /complete history/);
    const copy=join(dir, "copy");
    mkdirSync(copy,{recursive:true});
    await saveLocalGit(copy,repo);
    assert.equal(readFileSync(join(copy,".git","shallow"),"utf8"),tip.head+"\n");
    assert.equal((await loadLocalGit(copy)).head,tip.head);
  } finally { rmSync(dir,{force:true,recursive:true}); }
});

test("Git snapshots and verified Git history admit PsiDE-sized projects and enforce their ceilings", async () => {
  const files=new Map<string,Uint8Array>();
  const rows=new Map<string,{size:number}>();
  for(let n=0;n<2049;n++){
    const path="src/f"+n+".ts";
    files.set(path,bytes("export {};"));
    rows.set(path,{size:10});
    if(n===512 || n===2047){
      validateFiles(rows);
      const c=await commit(files,null,"many");
      assert.equal((await checkout(await importGit(null,c))).size,n+1);
    }
  }
  await refuses(()=>validateFiles(rows),/2048/);
  const c=await commit(files,null,"over");
  await refuses(()=>importGit(null,c),/2048/);
  await refuses(()=>validateFiles(new Map([["key.pem",{size:1}]])),/key material/);
  await refuses(()=>validateFiles(new Map([["huge.ts",{size:8388609}]])),/8 MiB/);
});
