import {test} from 'node:test';
import assert from 'node:assert/strict';
import {moveFunds,walletPage,KIND_FUNDS} from '../src/wallet-link.js';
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
