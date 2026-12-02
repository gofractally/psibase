import {test} from 'node:test';
import assert from 'node:assert/strict';
import {moveFunds,walletPage,KIND_FUNDS} from '../src/links.js';
import {initialMarket,marketUrl} from '../src/links.js';
const at={protocol:'https:',host:'exchange.psibase.localhost:8753',hostname:'exchange.psibase.localhost'};
test('a deposit and a withdrawal are links to the wallet\'s own pages, in the shape the wallet fixed',()=>{
  const d=moveFunds('deposit',3,'12.5','https://exchange.psibase.localhost:8753/?market=1',at);
  assert.equal(d.url,'https://tokens2.psibase.localhost:8753/deposit?custodian=exchange&kind=16&token=3&amount=12.5&return=https%3A%2F%2Fexchange.psibase.localhost%3A8753%2F%3Fmarket%3D1');
  assert.equal(d.how,'link');assert.equal(d.needsOffer,true);assert.equal(KIND_FUNDS,16);
  const w=moveFunds('withdraw',2,'','',at);
  assert.equal(w.url,'https://tokens2.psibase.localhost:8753/withdraw?custodian=exchange&kind=16&token=2');
  assert.equal(w.needsOffer,false);
});
test('never a plain send, and nothing but deposit or withdraw',()=>{
  assert.throws(()=>moveFunds('send',2,'1','',at));
  for(const kind of ['deposit','withdraw'])assert.ok(!moveFunds(kind,2,'1','',at).url.includes('/send'));
  assert.equal(walletPage('/history',at),'https://tokens2.psibase.localhost:8753/history');
});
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
  // with the stylesheet, no more than a browser asks one host for at a time (HTTP/1.1): one wave
  assert.ok(named.length+[...html.matchAll(/<link rel="stylesheet"/g)].length<=6);
  // and nothing in src/ imports a module that is not one of them
  for(const file of own){
    const text=await readFile(new URL(file,new URL('../',import.meta.url)),'utf8');
    for(const m of text.matchAll(/^import .* from '([^']+)';$/gm)) assert.ok(m[1]==='/common/common-lib.js'||own.includes(`./src/${m[1].slice(2)}`),`${file} imports ${m[1]}`);
  }
});
