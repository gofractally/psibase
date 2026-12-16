// What the page shows a person, held to its words: no technical terms, no
// token by a bare number, one button where the wallet must ask.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { ANOTHER, BACK, pickerHtml, unnamedHtml, accountName, asked, failureText, keepDraft, needHtml, offerHtml, purchaseHtml, takeDraft, tokenName, tokenNumber, yoursHtml } from '../src/view.js';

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
  // (What the library's `needsUser` answers for the wallet's refusal.)
  const need = { app: 'tokens', sentence: 'Pay 12.5 PSI to @symbol?', hop: 'https://tokens.open.localhost:8861/approve.html?request=0123456789abcdef0123456789abcdef&user=alice' };
  const html = needHtml(need);
  assert.match(html, /<p>Pay 12\.5 PSI to @symbol\?<\/p><button type="button" data-act="proceed">Continue in your wallet<\/button>/);
  assert.equal((html.match(/<button/g) ?? []).length, 1);
  assert.doesNotMatch(html, /0123456789abcdef/);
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
  const T0 = 1_800_000_000_000;
  keepDraft(storage, draft, T0);
  assert.deepEqual(takeDraft(storage, 'alice', T0 + 1000), { ...draft, at: T0, fresh: true });
  assert.equal(takeDraft(storage, 'alice', T0 + 1000), null, 'taken once');
  keepDraft(storage, draft, T0);
  assert.equal(takeDraft(storage, 'bob', T0), null, 'another account');
  for (const bad of [{ ...draft, name: 'go<ld' }, { ...draft, most: '12.5' }, { ...draft, token: '' }, 'text']) { keepDraft(storage, bad, T0); assert.equal(takeDraft(storage, 'alice', T0), null); }
  keepDraft(storage, { ...draft, where: 'later', token: '' }, T0);
  assert.equal(takeDraft(storage, 'alice', T0).where, 'later');
});

// THE FAULT: a purchase kept for a visit to the wallet was made by itself whenever `?resume=1` was opened, however
// long ago it was kept.
test('a draft kept more than ten minutes ago is still given, to fill the form, and is NOT fresh: the purchase is the person\'s press', async () => {
  const { KEPT_FOR_MS } = await import('../src/view.js');
  assert.equal(KEPT_FOR_MS, 10 * 60 * 1000);
  const store = new Map(), storage = { setItem: (k, v) => store.set(k, v), getItem: k => store.get(k) ?? null, removeItem: k => store.delete(k) };
  const draft = { user: 'alice', name: 'gold', most: '1250', where: 'token', token: '7' };
  const T0 = 1_800_000_000_000;
  keepDraft(storage, draft, T0);
  assert.equal(takeDraft(storage, 'alice', T0 + KEPT_FOR_MS).fresh, true);
  keepDraft(storage, draft, T0);
  assert.deepEqual(takeDraft(storage, 'alice', T0 + KEPT_FOR_MS + 1), { ...draft, at: T0, fresh: false });
  assert.equal(store.size, 0, 'removed as it is read');
  // (Kept with no time, or one ahead of the clock: not fresh.)
  storage.setItem('symbol-draft', JSON.stringify(draft));
  assert.equal(takeDraft(storage, 'alice', T0).fresh, false);
  keepDraft(storage, draft, T0 + 5000);
  assert.equal(takeDraft(storage, 'alice', T0).fresh, false);
  // The page buys by itself only what is fresh, and takes the draft out of the store before anything is asked.
  const { readFile } = await import('node:fs/promises');
  const app = await readFile(new URL('../src/app.js', import.meta.url), 'utf8');
  assert.ok(app.includes("if (!kept.fresh) say('That was more than ten minutes ago. Check it and press Buy.');"));
  assert.ok(app.includes("else if (state.offer?.state === 'for-sale') buy({"));
  assert.ok(app.indexOf('const kept = takeDraft(sessionStorage, state.user, Date.now());') > 0 && app.indexOf('const kept = takeDraft(sessionStorage, state.user, Date.now());') < app.indexOf('await check(kept.name);'));
  assert.ok(app.includes('keepDraft(sessionStorage, draft, Date.now())'));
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
  assert.match(html, /<header class="top" data-dock-hide>/);
  // Its own icon, for the dock: an SVG in the document itself (nothing fetched).
  assert.match(html, /<link rel="icon" type="image\/svg\+xml" href="data:image\/svg\+xml,%3Csvg/);
  const sources = ['app.js', 'view.js'].map(file => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8'));
  const shown = html + sources.join('');
  for (const jargon of [/smallest unit/i, /\bNFT\b/, /\bescrow\b/i, /transaction id/i, /Token #/]) assert.doesNotMatch(shown.replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, ''), jargon);
  // The page calls its own plugin through host.js and goes nowhere by itself: no fetch, no address of another app.
  for (const source of sources) {
    assert.doesNotMatch(source, /\bfetch\(|location\.(href|assign|replace)\s*[=(]|window\.open|common-lib/);
  }
  const host = readFileSync(new URL('../src/host.js', import.meta.url), 'utf8');
  // The hand-over is the library's: host.js builds no address and goes nowhere itself.
  // (It reads where the page is, for one plain link to the wallet's page of a token; it sends the page nowhere.)
  assert.doesNotMatch(host, /location\.(assign|replace)|location\.href\s*=|approve\.html|needs-user/);
  assert.match(host, /lib\.needsUser\(error\)/);
  assert.match(host, /plugin\.proceed\(need\)/);
});

const mine = { state: 'shown', more: false, tokens: [
  { token: { id: 7, label: 'alice.GOLD', note: '' }, yours: true, symbol: '', problem: '', unnamed: false },
  { token: { id: 9, label: 'OAK', note: 'alice.TREE' }, yours: true, symbol: 'OAK', problem: 'It is called OAK already. Take that off to give it another.', unnamed: false },
  { token: { id: 12, label: 'alice.#12', note: '' }, yours: true, symbol: '', problem: '', unnamed: true },
] };

test('the picker: the person\'s own tokens by what the wallet calls them, one that has a symbol not to be chosen, and "another token" for a number', () => {
  const html = pickerHtml(mine, '7');
  assert.match(html, /<select id="pick"/);
  assert.match(html, /<option value="7" selected>alice\.GOLD<\/option>/);
  assert.match(html, /<option value="9" disabled>OAK \(has a symbol\)<\/option>/);
  assert.match(html, /<option value="12">alice\.#12<\/option>/);
  assert.match(html, new RegExp(`<option value="${ANOTHER}">Another token…</option>`));
  // The number is typed only for "another token".
  const chosen = purchaseHtml(gold, { where: 'token', tokenText: '7', choice: mine.tokens[0], busy: false, signedIn: true, mine, picked: '7' });
  assert.match(chosen, /<input id="token"[^>]* hidden>/);
  assert.doesNotMatch(chosen, /data-act="buy" disabled/);
  const other = purchaseHtml(gold, { where: 'token', tokenText: '', choice: null, busy: false, signedIn: true, mine, picked: ANOTHER });
  assert.doesNotMatch(other, /<input id="token"[^>]* hidden>/);
  assert.match(other, /data-act="buy" disabled/);
});

test('without the person\'s leave the page offers to ask, with an (i); a refusal, or nothing read yet, leaves the number; no tokens is said', () => {
  const ask = pickerHtml({ state: 'ask', tokens: [], more: false }, '');
  assert.match(ask, /data-act="see-tokens">Choose from my tokens<\/button>/);
  assert.match(ask, /data-tip="Your wallet will ask whether Symbols may see the tokens you created/);
  assert.equal(pickerHtml({ state: 'refused', tokens: [], more: false }, ''), '');
  assert.equal(pickerHtml(null, ''), '');
  assert.match(pickerHtml({ state: 'shown', tokens: [], more: false }, ''), /You have not created a token yet/);
  for (const state of ['ask', 'refused']) assert.doesNotMatch(purchaseHtml(gold, { where: 'token', tokenText: '', choice: null, busy: false, signedIn: true, mine: { state, tokens: [], more: false }, picked: '' }), /<input id="token"[^>]* hidden>/);
});

test('a chosen token without a name of its own: one plain line, with the wallet\'s page where it is named; none where it has one', () => {
  const where = id => `https://tokens.open.localhost:8861/token/${id}`;
  const line = unnamedHtml(mine.tokens[2], where);
  assert.match(line, /This token has no name of its own yet\. <a href="https:\/\/tokens\.open\.localhost:8861\/token\/12" target="_blank" rel="noopener">Name it in your wallet<\/a>/);
  assert.match(line, /it cannot be changed later/);
  assert.equal(unnamedHtml(mine.tokens[0], where), '');
  assert.equal(unnamedHtml(null, where), '');
  const html = purchaseHtml(gold, { where: 'token', tokenText: '12', choice: mine.tokens[2], busy: false, signedIn: true, mine, picked: '12', walletToken: where });
  assert.match(html, /data-unnamed="12"/);
  assert.doesNotMatch(purchaseHtml(gold, { where: 'later', tokenText: '12', choice: mine.tokens[2], busy: false, signedIn: true, mine, picked: '12', walletToken: where }), /data-unnamed/);
});

// THE FAULT THIS HOLDS OFF: the field for a symbol had `id="name" name="name"`, which a password manager reads as a
// sign-in's first field (Safari lays its list of saved accounts over such a field).
test('the symbol field is nobody\'s sign-in to a browser: no name, no word a password manager reads, the opt-outs', async () => {
  const { readFile } = await import('node:fs/promises');
  const page = await readFile(new URL('../index.html', import.meta.url), 'utf8');
  const WORDS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;
  const inputs = page.match(/<input\b[^>]*>/g) ?? [];
  assert.equal(inputs.length, 1);
  const [field] = inputs;
  assert.doesNotMatch(field, /\sname=/);
  const said = what => new RegExp(`\\s${what}="([^"]*)"`).exec(field)?.[1];
  assert.equal(said('id'), 'symbol');
  assert.equal(said('placeholder'), 'GOLD');
  for (const what of ['id', 'placeholder', 'aria-label']) assert.doesNotMatch(said(what) ?? '', WORDS, what);
  for (const [what, value] of [['autocomplete', 'off'], ['autocorrect', 'off'], ['autocapitalize', 'none'], ['spellcheck', 'false'], ['data-1p-ignore', 'true'], ['data-lpignore', 'true'], ['data-bwignore', 'true'], ['data-form-type', 'other']]) assert.equal(said(what), value, what);
  assert.ok(page.includes('<label for="symbol">'));
  // The page's script and its style know the field by that id, and by no other.
  const app = await readFile(new URL('../src/app.js', import.meta.url), 'utf8');
  assert.equal(app.match(/\$\('name'\)/g), null);
  assert.ok(app.includes("$('symbol')"));
  assert.ok((await readFile(new URL('../style.css', import.meta.url), 'utf8')).includes('#symbol {'));
});
