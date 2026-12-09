import {test} from 'node:test';
import assert from 'node:assert/strict';
import {walletPage,KIND_FUNDS,needFrom,failureText,cameBackFromWallet} from '../src/links.js';
import {initialMarket,marketUrl} from '../src/links.js';
const at={protocol:'https:',host:'exchange.psibase.localhost:8753',hostname:'exchange.psibase.localhost'};
test('a deposit and a withdrawal are the plugin\'s to make: the page builds no wallet address that carries an amount',async()=>{
  const {readFile}=await import('node:fs/promises');
  const links=await import('../src/links.js');
  assert.equal(links.moveFunds,undefined);assert.equal(links.approvalPage,undefined);assert.equal(KIND_FUNDS,16);
  const app=await readFile(new URL('../src/app.js',import.meta.url),'utf8');
  // No link to the wallet's deposit, withdraw or send pages, and no amount in any address.
  assert.deepEqual(app.match(/\/deposit\?|\/withdraw\?|\/send\b|amount=/g),null);
  // A funds ticket is sent as any ticket: the plugin's `place`.
  assert.ok(app.includes("exchange.attempt('place', { draft: d })"));
  assert.equal(walletPage('/history',at),'https://tokens.psibase.localhost:8753/history');
});
test('the page goes to another app only on the person\'s press, in ONE place, and signs nobody in by itself',async()=>{
  const {readFile}=await import('node:fs/promises');
  const app=await readFile(new URL('../src/app.js',import.meta.url),'utf8');
  assert.equal((app.match(/location\.assign\(/g)||[]).length,1,'the hop, in proceed()');
  assert.deepEqual(app.match(/location\.href\s*=|location\.replace\(|signInUrls|\.session\(\)/g),null);
  // (One window opened beside the page, on a press: the wallet's page for the read grant, an address the wallet's own request named.)
  assert.equal((app.match(/window\.open\(/g)||[]).length,1);
  // The account is the library's: its rounds, not addresses built here.
  for(const round of ['who.signIn()','who.signOut()','who.switchTo(chosen)'])assert.ok(app.includes(round),round);
  // No token is called by a bare number.
  assert.deepEqual(app.match(/Token #|symbol: `#/g),null);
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
import {account,accountText,accountRoute,appSite,foreignText,thisApp,viewUrl,walletAccount} from '../src/links.js';
test('an account is written @name in one style, whole; an app\'s is a link to its site, a person\'s is not',()=>{
  assert.equal(account('alice',{},at),'<span class="account-name" data-account="alice">@alice</span>');
  assert.equal(account('tokens',{app:true},at),'<a class="account-name" data-account="tokens" href="https://tokens.psibase.localhost:8753">@tokens</a>');
  assert.equal(account('exchange',{app:true},at),'<a class="account-name" data-account="exchange" href="https://exchange.psibase.localhost:8753">@exchange</a>');
  assert.equal(thisApp(at),'exchange');
  // Somewhere better to open: the same style.
  assert.equal(account('exchange',{href:'https://tokens.psibase.localhost:8753/token/2/exchange/16'},at),'<a class="account-name" data-account="exchange" href="https://tokens.psibase.localhost:8753/token/2/exchange/16">@exchange</a>');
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
  assert.ok(app.includes("account(thisApp(), { app: true })")&&app.includes("account('tokens', { app: true })"));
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
  assert.equal(walletAccount(2,'',at),'https://tokens.psibase.localhost:8753/token/2/exchange/16');
  assert.equal(walletAccount(3,'sub',at),'https://tokens.psibase.localhost:8753/token/3/exchange/16/sub');
});

test('where the wallet must ask: its sentence as it said it and its approval page, from the failure; nothing else is such a request',()=>{
  const said='needs-user: tokens 0123456789abcdef0123456789abcdef: Move 0.5 BTC from your balance to your account at @exchange?';
  assert.deepEqual(needFrom(said,'alice',at),{app:'tokens',sentence:'Move 0.5 BTC from your balance to your account at @exchange?',hop:'https://tokens.psibase.localhost:8753/approve.html?request=0123456789abcdef0123456789abcdef&user=alice'});
  assert.equal(needFrom('not-granted: you have not let exchange read your balances','alice',at),null);
  assert.equal(needFrom('needs-user: tokens a/../b?x=1: decide','alice',at),null);
  assert.equal(needFrom(said,'',at),null);
  assert.equal(needFrom(undefined,'alice',at),null);
  assert.equal(failureText(new Error('declined: You declined it in your wallet. Nothing was moved.')),'You declined it in your wallet. Nothing was moved.');
  assert.equal(failureText(new Error('This amount is too small to withdraw.')),'This amount is too small to withdraw.');
  assert.equal(cameBackFromWallet('?funds=back&market=3'),true);
  assert.equal(cameBackFromWallet('?status=deposited'),false);
});
