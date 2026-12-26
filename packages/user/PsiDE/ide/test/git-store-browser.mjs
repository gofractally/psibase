// Real IndexedDB, including transaction rollback across two connections.
// In-memory module origin, disposable browser profile and no HTTP requests.
import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
import {createRequire} from 'node:module'
import {resolve} from 'node:path'

const pw=createRequire(process.env.PLAYWRIGHT_CORE ? resolve(process.env.PLAYWRIGHT_CORE,'package.json') : import.meta.url)('playwright-core')
const browser=await pw.chromium.launch({executablePath:process.env.CHROME})
try {
  const page=await browser.newPage()
  await page.route('**/*',async route=>{
    const path=new URL(route.request().url()).pathname
    if(path==='/')return route.fulfill({contentType:'text/html',body:'<!doctype html>'})
    if(!['/files.mjs','/git.mjs','/git-store.mjs'].includes(path))return route.abort()
    await route.fulfill({contentType:'text/javascript',body:await readFile(new URL('..'+path,import.meta.url))})
  })
  await page.goto('https://git.invalid/')
  const report=await page.evaluate(async()=>{
    const {commit,createBranch,checkout}=await import('./git.mjs')
    const {openGitStore,readRepo,writeRepo}=await import('./git-store.mjs')
    const open=()=>new Promise((resolve,reject)=>{
      const req=indexedDB.open('test',1)
      req.onupgradeneeded=()=>req.result.createObjectStore('projects')
      req.onsuccess=()=>resolve(req.result)
      req.onerror=()=>reject(req.error)
    })
    const db=await open(), peer=await open()
    function transact(run){
      return new Promise((resolve,reject)=>{
        const tx=db.transaction('projects','readwrite')
        const request=run(tx.objectStore('projects'))
        tx.oncomplete=()=>resolve(request?.result)
        tx.onabort=()=>reject(tx.error || Error('aborted'))
      })
    }
    const key='git/alpha'
    const bytes=x=>new TextEncoder().encode(x)
    const files=x=>new Map([['a',bytes(x)],['b',bytes('unchanged')]])
    const one=await commit(files('one'),null,'first')
    await transact(store=>store.put(one,key))
    const raw=()=>transact(store=>store.get(key))
    const count=()=>transact(store=>store.count())
    let rollback=false
    try {
      await transact(store=>readRepo(store,key,()=>store.transaction.abort()))
    } catch {rollback=(await raw()).objects instanceof Map && await count()===1}
    const a=openGitStore(db),b=openGitStore(peer)
    const migrated=await a.read(key)
    const split=!(await raw()).objects && await count()===1+one.objects.size
    const previous=await b.read(key)
    const before=await count()
    const next=await a.save(key,await commit(files('two'),migrated,'next'),migrated)
    const added=await count()-before
    const branch=await b.save(key,createBranch(next,'feature'),next)
    const branchAdded=await count()-before-added
    let stale=false
    try{await b.save(key,previous,previous)}catch(e){stale=e.message.includes('changed')}
    const value=await a.read(key)
    const recovered=new TextDecoder().decode((await checkout(value)).get('a'))
    // A synchronous clone failure after checkout and immutable writes have
    // been enqueued must roll all rows back, including the checkout.
    const broken=await commit(files('three'),branch,'failure')
    broken.notSerializable=()=>{}
    const record=await raw()
    let atomic=false
    try{
      await transact(store=>{
        store.put(files('three'),'checkout')
        writeRepo(store,key,broken,record)
      })
    } catch {
      atomic=(await count())===before+added && !(await transact(store=>store.get('checkout'))) &&
        (await b.read(key)).head===branch.head
    }
    const race=await Promise.allSettled([a.save(key,createBranch(value,'A'),value), b.save(key,createBranch(value,'B'),value)])
    const wins=race.filter(r=>r.status==='fulfilled').length
    db.close()
    peer.close()
    return {rollback,split,added,branchAdded,stale,recovered,atomic,wins}
  })
  assert.deepEqual(report,{rollback:true,split:true,added:3,branchAdded:0,stale:true,recovered:'two',atomic:true,wins:1})
  console.log('Git IndexedDB migration, rollback, incremental writes and concurrent tabs passed',report)
} finally {await browser.close()}
