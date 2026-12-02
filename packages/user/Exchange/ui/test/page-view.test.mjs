import {test} from 'node:test';
import assert from 'node:assert/strict';
import {initialMarket,marketUrl} from '../src/page-view.js';
test('a deep link names a market by its number; a kept draft\'s market comes first',()=>{
  assert.equal(initialMarket('?market=101',null),'101');
  assert.equal(initialMarket('?market=101',{market:'7'}),'7');
  assert.equal(initialMarket('?market=0',null),null);
  assert.equal(initialMarket('?market=1e3',null),null);
  assert.equal(initialMarket('?market=18446744073709551616',null),null);
  assert.equal(initialMarket('',{market:''}),null);
});
test('the address follows the open market',()=>{
  assert.equal(marketUrl('https://exchange.example/?x=1&market=3','12'),'https://exchange.example/?x=1&market=12');
  assert.throws(()=>marketUrl('https://exchange.example/','abc'),/Invalid market/);
});
test('index.html names every module of the page (modulepreload): each is asked for with the document, not after app.js was read',async()=>{
  const {readFile,readdir}=await import('node:fs/promises');
  const html=await readFile(new URL('../index.html',import.meta.url),'utf8');
  const named=[...html.matchAll(/<link rel="modulepreload" href="([^"]+)">/g)].map(m=>m[1]).sort();
  const own=(await readdir(new URL('../src/',import.meta.url))).filter(f=>f.endsWith('.js')).map(f=>`./src/${f}`);
  assert.deepEqual(named,['/common/common-lib.js',...own].sort());
  // and nothing in src/ imports a module that is not one of them
  for(const file of own){
    const text=await readFile(new URL(file,new URL('../',import.meta.url)),'utf8');
    for(const m of text.matchAll(/^import .* from '([^']+)';$/gm)) assert.ok(m[1]==='/common/common-lib.js'||own.includes(`./src/${m[1].slice(2)}`),`${file} imports ${m[1]}`);
  }
});
