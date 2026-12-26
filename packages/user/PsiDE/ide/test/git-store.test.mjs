import {test} from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp,rm,stat,readFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {execFileSync} from 'node:child_process'
import {commit,checkout,commitRefs,createBranch,gitObjectId,importGit} from '../git.mjs'
import {openGitDirectory} from '../git-store-node.mjs'

const bytes=text=>new TextEncoder().encode(text)
const files=value=>new Map([['one',bytes(value)],['two',bytes('unchanged')]])

test('Git signs exactly the unsigned commit including its LF and folds the signature like Git',async()=>{
  const root=await commit(files('a'),null,'root','Ada',10)
  const args=[files('b'),root,'second\r\n\r\nmessage','Ada <ada@example.org>',12]
  const plain=await commit(...args)
  const signature='-----BEGIN SSH SIGNATURE-----\nQUJD\n-----END SSH SIGNATURE-----\n'
  const signed=await commit(...args,{sign:async payload=>{
    assert.deepEqual(payload,plain.objects.get(plain.head).bytes)
    payload.fill(0)
    return signature
  }})
  const raw=signed.objects.get(signed.head).bytes
  const expected=Buffer.from(plain.objects.get(plain.head).bytes).toString().replace('\n\n','\ngpgsig '+signature.trimEnd().replaceAll('\n','\n ')+'\n\n')
  assert.equal(Buffer.from(raw).toString(),expected)
  assert.deepEqual(commitRefs(raw).parents,[root.head])
  assert.equal(execFileSync('git',['hash-object','-t','commit','--stdin'],{input:raw,encoding:'utf8'}).trim(),signed.head)
  for(const bad of [null,'','\nparent xyz','-----BEGIN SSH SIGNATURE-----\n\n-----END SSH SIGNATURE-----']) {
    await assert.rejects(commit(...args,{sign:()=>bad}),/signature/)
  }
  await assert.rejects(commit(...args,{sign:()=>{throw Error('refused')}}),/refused/)
  assert.equal(root.commits.size,1)
})

test('local import and branch operations accept more than 512 exact commits',async()=>{
  const repo=await commit(files('a'),null,'root','Ada',1)
  let head=repo.head
  for(let i=0;i<550;++i) {
    const payload=bytes('tree '+repo.tree+'\nparent '+head+'\nauthor Ada <a@b> 2 +0000\ncommitter Ada <a@b> 2 +0000\n\n'+i+'\n')
    const oid=await gitObjectId('commit',payload)
    repo.objects.set(oid,{kind:'commit',bytes:payload})
    repo.commits.set(oid,{oid,tree:repo.tree,parents:[head],message:String(i),author:'Ada',epoch:2})
    head=oid
  }
  const result=await importGit(null,{...repo,head})
  assert.equal(result.history.length,551)
  assert.equal(createBranch(result,'old',repo.head).history.length,1)
  assert.deepEqual(await checkout(result),files('a'))
})

test('filesystem storage writes immutable loose objects once, rejects stale saves and survives failed writes',async t=>{
  const root=await mkdtemp(join(tmpdir(),'git-store-'))
  t.after(()=>rm(root,{recursive:true,force:true}))
  const store=await openGitDirectory(root), other=await openGitDirectory(root)
  assert.equal(await store.read(),null)
  const one=await store.save(await commit(files('a'),null,'first'))
  const path=join(root,'objects',one.head.slice(0,2),one.head.slice(2))
  const first=await stat(path,{bigint:true})
  const prior=await other.read()
  const next=await commit(files('b'),one,'second')
  const two=await store.save(next,one)
  assert.equal((await stat(path,{bigint:true})).mtimeNs,first.mtimeNs)
  assert.deepEqual(await checkout(await other.read()),files('b'))
  await assert.rejects(other.save(createBranch(prior,'stale'),prior),/changed/)
  const bad=await commit(files('c'),two,'third')
  bad.objects.get(bad.head).bytes[bad.objects.get(bad.head).bytes.length-1]=0
  await assert.rejects(store.save(bad,two),/Invalid Git object/)
  assert.equal((await store.read()).head,two.head)
  assert.equal((await readFile(join(root,'refs.json'),'utf8')).includes('unchanged'),false)
  const fixed=await commit(files('c'),two,'third')
  assert.equal((await store.save(fixed,two)).head,fixed.head)
})
