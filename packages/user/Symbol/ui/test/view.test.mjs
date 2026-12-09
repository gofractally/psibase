// What the page shows a person, held to its words: no technical terms, no
// token by a bare number, one button where the wallet must ask.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { BACK, accountName, asked, failureText, keepDraft, needFrom, needHtml, offerHtml, purchaseHtml, takeDraft, tokenName, tokenNumber, yoursHtml } from '../src/view.js';

const gold = { symbol: 'GOLD', state: 'for-sale', says: 'GOLD is available for 12.5 PSI.', price: '12.5', price_units: '1250', paid_in: { id: 1, label: 'PSI', note: 'symbol.#1' } };
const hers = { token: { id: 7, label: 'alice.#7', note: '' }, yours: true, symbol: '', problem: '' };
const at = { protocol: 'https:', host: 'symbol.open.localhost:8861' };

test('a name for sale: the plugin\'s sentence, an (i) about the price, and one button that says what it does', () => {
  assert.match(offerHtml(gold), /GOLD is available for 12\.5 PSI\./);
  assert.match(offerHtml(gold), /class="info"[^>]*data-tip="The price moves with demand/);
  const html = purchaseHtml(gold, { where: 'token', tokenText: '7', choice: hers, busy: false, signedIn: true });
  assert.match(html, /data-act="buy">Buy GOLD for 12\.5 PSI<\/button>/);
  assert.match(html, /alice\.#7/);
  assert.equal((html.match(/data-act="buy"/g) ?? []).length, 1);
});

test('the button waits for a token that can take a symbol, and not when the symbol is kept for later', () => {
  const off = purchaseHtml(gold, { where: 'token', tokenText: '', choice: null, busy: false, signedIn: true });
  assert.match(off, /data-act="buy" disabled/);
  const theirs = purchaseHtml(gold, { where: 'token', tokenText: '8', choice: { ...hers, problem: 'Only the account that created a token gives it a symbol.' }, busy: false, signedIn: true });
  assert.match(theirs, /data-act="buy" disabled/);
  assert.match(theirs, /data-token-problem>Only the account that created a token gives it a symbol\./);
  const later = purchaseHtml(gold, { where: 'later', tokenText: '', choice: null, busy: false, signedIn: true });
  assert.doesNotMatch(later, /data-act="buy" disabled/);
});

test('nothing to buy: no button; signed out: sign in, and no purchase', () => {
  assert.equal(purchaseHtml({ ...gold, state: 'taken', says: 'GOLD is taken. Try another name.' }, { where: 'token', signedIn: true }), '');
  assert.equal(purchaseHtml(null, { signedIn: true }), '');
  const out = purchaseHtml(gold, { where: 'token', tokenText: '', choice: null, busy: false, signedIn: false });
  assert.match(out, /data-act="sign-in"/);
  assert.doesNotMatch(out, /data-act="buy"/);
});

test('a token is called by the wallet\'s rule: its symbol with an (i) for its creator\'s name, or that name', () => {
  assert.match(tokenName({ id: 1, label: 'PSI', note: 'symbol.#1' }), />PSI<\/span> <button class="info"[^>]*data-tip="symbol\.#1: the name its creator gave it\."/);
  assert.equal(tokenName({ id: 7, label: 'alice.GOLD', note: '' }), '<span class="token-name" data-token="7">alice.GOLD</span>');
});

test('where the wallet must ask: its own sentence, as it said it, and ONE button; the id is not shown', () => {
  const need = needFrom('needs-user: tokens 0123456789abcdef0123456789abcdef: Pay 12.5 PSI to @symbol?', 'alice', at);
  assert.deepEqual(need, { app: 'tokens', sentence: 'Pay 12.5 PSI to @symbol?', hop: 'https://tokens.open.localhost:8861/approve.html?request=0123456789abcdef0123456789abcdef&user=alice' });
  const html = needHtml(need);
  assert.match(html, /<p>Pay 12\.5 PSI to @symbol\?<\/p><button type="button" data-act="proceed">Continue in your wallet<\/button>/);
  assert.equal((html.match(/<button/g) ?? []).length, 1);
  assert.doesNotMatch(html, /0123456789abcdef/);
  // Any other failure is not such a request; nor one with nobody signed in.
  assert.equal(needFrom('declined: You declined the payment in your wallet. Nothing was bought.', 'alice', at), null);
  assert.equal(needFrom('needs-user: tokens x y z', 'alice', at), null);
  assert.equal(needFrom('needs-user: tokens abc: text', null, at), null);
  // A request's id cannot write the address.
  assert.equal(needFrom('needs-user: tokens a&user=bob: text', 'alice', at), null);
});

test('your symbols: each with its one act; none, a failure and signed out each say so', () => {
  const rows = [{ symbol: 'gold', nft: 3, offered: true }, { symbol: 'oak', nft: 4, offered: false }];
  const html = yoursHtml({ signedIn: true, rows, more: true, failed: '', putting: null });
  assert.match(html, /data-symbol="gold"><span class="sym">GOLD<\/span><button[^>]*data-act="put" data-name="gold">Put on a token/);
  assert.match(html, /data-act="more">Show more/);
  assert.match(yoursHtml({ signedIn: true, rows, more: false, failed: '', putting: 'oak' }), /<form class="put" data-put="oak">/);
  assert.match(yoursHtml({ signedIn: true, rows: [], more: false, failed: '', putting: null }), /You have no symbols waiting/);
  assert.match(yoursHtml({ signedIn: true, rows: [], more: false, failed: 'the node did not answer', putting: null }), /could not be shown: the node did not answer/);
  assert.match(yoursHtml({ signedIn: false, rows, more: false, failed: '', putting: null }), /Sign in to see your symbols/);
});

test('what is drawn is escaped, whoever wrote it', () => {
  assert.doesNotMatch(offerHtml({ ...gold, says: '<img src=x onerror=1>' }), /<img/);
  assert.doesNotMatch(needHtml({ app: 'tokens', sentence: '<script>1</script>', hop: 'x' }), /<script>/);
  assert.equal(accountName('alice'), '<span class="account-name" data-account="alice">@alice</span>');
});

test('a token number is digits in range; a failure is shown without its kind', () => {
  assert.equal(tokenNumber(' 7 '), 7);
  for (const bad of ['', '0', '-1', '7.5', '4294967296', 'seven', '1e3']) assert.equal(tokenNumber(bad), null, bad);
  assert.equal(failureText(new Error('chain: That token has a symbol already. Take it off first.')), 'That token has a symbol already. Take it off first.');
  assert.equal(failureText(new Error('GOLD is taken. Try another name.')), 'GOLD is taken. Try another name.');
});

test('a draft is kept for one return, for the account that made it, and nothing malformed is taken', () => {
  const store = new Map(), storage = { setItem: (k, v) => store.set(k, v), getItem: k => store.get(k) ?? null, removeItem: k => store.delete(k) };
  const draft = { user: 'alice', name: 'gold', most: '1250', where: 'token', token: '7' };
  keepDraft(storage, draft);
  assert.deepEqual(takeDraft(storage, 'alice'), draft);
  assert.equal(takeDraft(storage, 'alice'), null, 'taken once');
  keepDraft(storage, draft);
  assert.equal(takeDraft(storage, 'bob'), null, 'another account');
  for (const bad of [{ ...draft, name: 'go<ld' }, { ...draft, most: '12.5' }, { ...draft, token: '' }, 'text']) { keepDraft(storage, bad); assert.equal(takeDraft(storage, 'alice'), null); }
  keepDraft(storage, { ...draft, where: 'later', token: '' });
  assert.equal(takeDraft(storage, 'alice').where, 'later');
});

test('what the address asks: to go on, or a token and a name to start with; nothing else is read from it', () => {
  assert.deepEqual(asked(new URL(BACK, 'https://symbol.x').search), { resume: true, token: null, name: '' });
  assert.deepEqual(asked('?token=7&name=Gold&price=1&status=approved'), { resume: false, token: 7, name: 'gold' });
  assert.deepEqual(asked('?token=abc&name=g0ld'), { resume: false, token: null, name: '' });
});

test('the page: host-only, its modules preloaded, the dock\'s chrome marked, no technical words, no navigation of its own', () => {
  const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
  assert.match(html, /<meta name="psibase-plugins" content="host-only"/);
  for (const file of readdirSync(new URL('../src', import.meta.url))) assert.ok(html.includes(`href="./src/${file}"`), `${file} is preloaded`);
  assert.match(html, /class="who" data-dock-hide/);
  const sources = ['app.js', 'view.js'].map(file => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8'));
  const shown = html + sources.join('');
  for (const jargon of [/smallest unit/i, /\bNFT\b/, /\bescrow\b/i, /transaction id/i, /Token #/]) assert.doesNotMatch(shown.replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, ''), jargon);
  // The page calls its own plugin through host.js and goes nowhere by itself: no fetch, no address of another app.
  for (const source of sources) {
    assert.doesNotMatch(source, /\bfetch\(|location\.(href|assign|replace)\s*[=(]|window\.open|common-lib/);
  }
  const host = readFileSync(new URL('../src/host.js', import.meta.url), 'utf8');
  assert.equal((host.match(/location\.assign/g) ?? []).length, 1, 'one hop, in host.js, on the person\'s press');
});
