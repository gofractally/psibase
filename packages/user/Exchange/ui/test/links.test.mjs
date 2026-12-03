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

import {readFileSync} from 'node:fs';
import {account,accountText,accountRoute,appSite,foreignText,livenessLine,thisApp,viewUrl,walletAccount} from '../src/links.js';
test('an account is written @name in one style, whole; an app\'s is a link to its site, a person\'s is not',()=>{
  assert.equal(account('alice',{},at),'<span class="account-name" data-account="alice">@alice</span>');
  assert.equal(account('tokens2',{app:true},at),'<a class="account-name" data-account="tokens2" href="https://tokens2.psibase.localhost:8753">@tokens2</a>');
  assert.equal(account('exchange',{app:true},at),'<a class="account-name" data-account="exchange" href="https://exchange.psibase.localhost:8753">@exchange</a>');
  assert.equal(thisApp(at),'exchange');
  // Somewhere better to open: the same style.
  assert.equal(account('exchange',{href:'https://tokens2.psibase.localhost:8753/token/2/exchange/16'},at),'<a class="account-name" data-account="exchange" href="https://tokens2.psibase.localhost:8753/token/2/exchange/16">@exchange</a>');
  // Whole and exact: a long name is not shortened or re-cased.
  assert.ok(account('a-very-long-name12',{},at).includes('>@a-very-long-name12<'));
  // What is not an account name is never made a link, and is escaped.
  assert.equal(appSite('evil.example/x',at),null);
  assert.equal(account('<img>',{app:true},at),'<span class="account-name" data-account="&lt;img&gt;">@&lt;img&gt;</span>');
  assert.equal(accountText('bob'),'@bob');
});
test('text somebody else wrote is not searched for accounts: a memo with @bank is plain text',()=>{
  const memo=foreignText('pay @bank <b>now</b>');
  assert.equal(memo,'pay @bank &lt;b&gt;now&lt;/b&gt;');
  assert.ok(!memo.includes('account-name')&&!memo.includes('<a'));
});
test('no template of the page prints an account name except through account() / accountText()',()=>{
  const app=readFileSync(new URL('../src/app.js',import.meta.url),'utf8');
  // No "@" written in front of an interpolation, and no user or account interpolated bare.
  assert.deepEqual(app.match(/@\$\{/g),null);
  assert.deepEqual(app.match(/\$\{\s*(esc\()?\s*(state\.user|state\.accounts\b[^}]*|thisApp\(\))\s*\)?\s*\}/g),null);
  // The class is written by the one function only.
  assert.deepEqual(app.match(/class="account-name"|data-account=/g),null);
  const html=readFileSync(new URL('../index.html',import.meta.url),'utf8');
  assert.deepEqual(html.match(/class="account-name"|data-account=/g),null);
  // And the function is what the places that show one use.
  assert.ok((app.match(/account\(state\.user\)/g)||[]).length>=4);
  // No possessive after a name.
  assert.deepEqual(app.match(/account\([^`]*?\)\}(’|')s/g),null);
  assert.ok(app.includes("account(thisApp(), { app: true })")&&app.includes("account('tokens2', { app: true })"));
});
test('/account is the account view, of one token where the address says; the wallet\'s page of a trading balance',()=>{
  assert.deepEqual(accountRoute('/account',''),{token:null});
  assert.deepEqual(accountRoute('/account/','?token=3'),{token:'3'});
  assert.deepEqual(accountRoute('/account','?token=abc'),{token:null});
  assert.deepEqual(accountRoute('/account','?token=0'),{token:null});
  assert.equal(accountRoute('/',''),null);
  assert.equal(accountRoute('/accounts',''),null);
  assert.equal(viewUrl('https://exchange.psibase.localhost:8753/?market=1','account'),'https://exchange.psibase.localhost:8753/account?market=1');
  assert.equal(viewUrl('https://exchange.psibase.localhost:8753/account?market=1&token=2','trade'),'https://exchange.psibase.localhost:8753/?market=1');
  assert.equal(walletAccount(2,'',at),'https://tokens2.psibase.localhost:8753/token/2/exchange/16');
  assert.equal(walletAccount(3,'sub',at),'https://tokens2.psibase.localhost:8753/token/3/exchange/16/sub');
});
test('the liveness line: fresh, behind, stalled, and back, from what was heard and a clock',()=>{
  const heard={head:120,block:120,heard:'21:40:05',state:'fresh',live:true,stall_ms:5000,behind_blocks:3};
  let line=livenessLine(heard,2100);
  assert.equal(line.state,'fresh');
  assert.equal(line.text,'Head block 120 · heard 2 s ago (21:40:05 UTC) · data at block 120');
  // The same answer, later by the page's clock: the age counts up, then it is a stall.
  assert.equal(livenessLine(heard,4900).state,'fresh');
  line=livenessLine(heard,12300);
  assert.equal(line.state,'stalled');
  assert.ok(line.text.startsWith('STALLED · no news from the node for 12 s · last block heard 120 (21:40:05 UTC)'),line.text);
  assert.ok(line.text.includes('cannot tell which'));
  assert.ok(livenessLine({...heard,live:false},12300).text.includes('stream ended'));
  assert.ok(livenessLine(heard,75000).text.includes('1 min 15 s'));
  // Behind: what is held is more than a few blocks below the head heard of.
  line=livenessLine({...heard,head:127},800);
  assert.equal(line.state,'behind');
  assert.equal(line.text,'BEHIND · data at block 120, head 127 · heard 0 s ago (21:40:05 UTC)');
  assert.equal(livenessLine({...heard,head:123},800).state,'fresh');
  // News again: fresh by itself.
  assert.equal(livenessLine({...heard,head:128,block:128},300).state,'fresh');
  // Nothing followed.
  assert.equal(livenessLine(null,0).state,'off');
  assert.equal(livenessLine({...heard,state:'off'},0).state,'off');
});
