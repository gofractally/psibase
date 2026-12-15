// What the page shows, held to what a person reads: the pure functions of
// site/src/view.js, and the page's own files read as text.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import { BACK, accountName, asked, doneHtml, failureText, keepDraft, needHtml, offerHtml, purchaseHtml, takeDraft } from '../site/src/view.js';

const carol = { name: 'carol', state: 'for-sale', says: 'This name is for sale for 25.00 PSI.', price: '25.00', price_units: 2500, paid_in: { id: 3, label: 'PSI', note: '' } };

test('an account name is drawn in one place: the @ mark, whole, in one style', () => {
  assert.equal(accountName('alice'), '<span class="account-name" data-account="alice">@alice</span>');
  // Every name the page shows goes through it: the name asked about, the one on the button, the one bought.
  assert.match(offerHtml(carol), /<span class="account-name" data-account="carol">@carol<\/span>/);
  assert.match(purchaseHtml(carol, { busy: false, signedIn: true }), /Buy <span class="account-name" data-account="carol">@carol<\/span> for 25\.00 PSI/);
  assert.match(doneHtml({ name: 'carol', text: 'It is registered, and your account owns it.', block: 7 }), /@carol<\/span><span data-done>It is registered/);
});

test('the sentence about a name is the plugin\'s, and the price has its (i) only where there is one', () => {
  assert.match(offerHtml(carol), /<span data-offer="for-sale">This name is for sale for 25\.00 PSI\.<\/span> <button class="info"/);
  const taken = offerHtml({ ...carol, state: 'taken', says: 'This name is taken. Try another.' });
  assert.match(taken, /@carol<\/span><span data-offer="taken">This name is taken\. Try another\.<\/span>$/);
  assert.equal(offerHtml(null), '');
});

test('text that cannot be a name is never drawn as an account', () => {
  const html = offerHtml({ name: 'no name', state: 'not-a-name', says: 'An account name has 1 to 24 characters.', price: '', price_units: 0, paid_in: { id: 0, label: '', note: '' } });
  assert.doesNotMatch(html, /account-name|@/);
  assert.match(html, /An account name has 1 to 24 characters\./);
});

test('only a name for sale has a button; nobody signed in is asked to sign in', () => {
  for (const state of ['free', 'taken', 'not-sold', 'not-a-name']) assert.equal(purchaseHtml({ ...carol, state }, { busy: false, signedIn: true }), '', state);
  assert.match(purchaseHtml(carol, { busy: false, signedIn: false }), /data-act="sign-in"/);
  assert.doesNotMatch(purchaseHtml(carol, { busy: false, signedIn: false }), /data-act="buy"/);
  assert.match(purchaseHtml(carol, { busy: true, signedIn: true }), /data-act="buy" disabled>Buying…/);
});

test('what is drawn is escaped, whoever wrote it', () => {
  assert.doesNotMatch(offerHtml({ ...carol, says: '<img src=x onerror=1>' }), /<img/);
  assert.doesNotMatch(offerHtml({ ...carol, name: '<b>x' }), /<b>/);
  assert.doesNotMatch(needHtml({ app: 'tokens', sentence: '<script>1</script>', hop: 'x' }), /<script>/);
  assert.match(needHtml({ app: 'tokens', sentence: 'Approve this payment.', hop: 'x' }), /Continue in your wallet/);
  assert.match(needHtml({ app: 'exchange', sentence: 'x', hop: 'x' }), /Continue in <span class="account-name" data-account="exchange">@exchange<\/span>/);
});

test('a failure is shown without its kind', () => {
  assert.equal(failureText(new Error('chain: This name is taken. Try another.')), 'This name is taken. Try another.');
  assert.equal(failureText(new Error('declined: You declined the payment in your wallet. Nothing was bought.')), 'You declined the payment in your wallet. Nothing was bought.');
  assert.equal(failureText(new Error('Names of 6 characters are not sold now.')), 'Names of 6 characters are not sold now.');
});

test('a draft is kept for one return, for the account that made it, and nothing malformed is taken', () => {
  const store = new Map(), storage = { setItem: (k, v) => store.set(k, v), getItem: k => store.get(k) ?? null, removeItem: k => store.delete(k) };
  const draft = { user: 'alice', name: 'carol', most: 2500 };
  keepDraft(storage, draft);
  assert.deepEqual(takeDraft(storage, 'alice'), draft);
  assert.equal(takeDraft(storage, 'alice'), null, 'taken once');
  keepDraft(storage, draft);
  assert.equal(takeDraft(storage, 'bob'), null, 'another account');
  for (const bad of [{ ...draft, name: 'Ca<rol' }, { ...draft, most: '12.5' }, { ...draft, most: -1 }, { ...draft, name: '' }, 'text']) { keepDraft(storage, bad); assert.equal(takeDraft(storage, 'alice'), null); }
  // An amount too large for a number reaches the page as its digits.
  keepDraft(storage, { ...draft, most: '18446744073709551615' });
  assert.equal(takeDraft(storage, 'alice').most, '18446744073709551615');
});

test('what the address asks: to go on, or a name to start with; nothing else is read from it', () => {
  assert.deepEqual(asked(new URL(BACK, 'https://namemarket.x').search), { resume: true, name: '' });
  assert.deepEqual(asked('?name=Carol&price=1&status=approved'), { resume: false, name: 'carol' });
  assert.deepEqual(asked('?name=car%20ol'), { resume: false, name: '' });
});

test('the page: host-only, its modules preloaded, the dock\'s chrome marked, no technical words, no navigation of its own', () => {
  const html = readFileSync(new URL('../site/index.html', import.meta.url), 'utf8');
  assert.match(html, /<meta name="psibase-plugins" content="host-only"/);
  for (const file of readdirSync(new URL('../site/src', import.meta.url))) assert.ok(html.includes(`href="./src/${file}"`), `${file} is preloaded`);
  assert.match(html, /<header class="top" data-dock-hide>/);
  // Its own icon, for the dock: an SVG in the document itself (nothing fetched).
  assert.match(html, /<link rel="icon" type="image\/svg\+xml" href="data:image\/svg\+xml,%3Csvg/);
  const sources = ['app.js', 'view.js'].map(file => readFileSync(new URL(`../site/src/${file}`, import.meta.url), 'utf8'));
  const shown = html + sources.join('');
  for (const jargon of [/smallest unit/i, /\bNFT\b/, /\bescrow\b/i, /transaction id/i, /Token #/, /\bpql\b/i]) assert.doesNotMatch(shown.replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, ''), jargon);
  // The page calls its own plugin through host.js and goes nowhere by itself: no fetch, no address of another app.
  for (const source of sources) {
    assert.doesNotMatch(source, /\bfetch\(|location\.(href|assign|replace)\s*[=(]|window\.open|common-lib/);
  }
  // An account's name is written by the one function, never by hand.
  assert.deepEqual(sources.map(source => (source.match(/@\$\{/g) ?? []).length), [0, 1]);
});
