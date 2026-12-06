// The cases both views are held to: client-plugin/tests/view-cases.json, made
// by the plugin's own tests from the plugin's own functions. The page draws
// each (draw.js) and must show every text of its `says`; the terminal view's
// tests (cli-view/tests/screen.rs) hold the terminal to the same file.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { AVAILABLE, accessHtml, actionsHtml, estimateParts, fieldValues, formDraft, formHtml, historyHtml, linkHtml, livenessLine, loansHtml, marketRowHtml, ordersHtml, positionHtml, sentHtml, shareHtml, typedValues } from '../src/draw.js';

const cases = JSON.parse(await readFile(new URL('../../client-plugin/tests/view-cases.json', import.meta.url), 'utf8'));
// What a person reads of markup: the text between the tags and what stands in the fields.
const unescape = text => text.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');
const read = html => unescape(html.replace(/<input\b[^>]*\bvalue="([^"]*)"[^>]*>/g, ' $1 ').replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' '));
const shows = (text, c) => { for (const said of c.says) assert.ok(text.includes(said), `${c.name}: the page does not say ${JSON.stringify(said)} in ${JSON.stringify(text)}`); };

test('every row of the user\'s own says what the plugin says of it, in the open market\'s panel and in the account\'s list', () => {
  assert.ok(cases.rows.length >= 12);
  for (const c of cases.rows) {
    const html = c.list === 'orders' ? ordersHtml([c.row], []) : c.list === 'stops' ? ordersHtml([], [c.row]) : c.list === 'loans' ? loansHtml([c.row]) : shareHtml(c.row, c.list, 0);
    shows(read(html), c);
    shows(read(positionHtml(c.row, 0)), c);
    // each action the plugin gave is a button that names the row and the action; nothing else is offered
    const buttons = [...actionsHtml(c.row.shown, c.list, 3).matchAll(/<button [^>]*data-row-action="([^"]+)" data-list="([^"]+)" data-at="3" data-action-at="(\d)"[^>]*>([^<]*)</g)];
    assert.deepEqual(buttons.map(b => [b[1], b[2], unescape(b[4])]), c.row.shown.actions.map(a => [a.draft.kind, c.list, a.label]), c.name);
    assert.equal((html.match(/data-row-action=/g) || []).length, c.row.shown.actions.length, c.name);
  }
  // a filled order offers no cancel
  const filled = cases.rows.find(c => c.name.startsWith('a filled ask'));
  assert.ok(!ordersHtml([filled.row], []).includes('data-row-action="cancel"'));
});

test('the list of markets is in the plugin\'s order with its marks, and the line that asks is the plugin\'s', () => {
  for (const c of cases.lists) {
    const html = c.markets.map(m => marketRowHtml(m)).join('');
    shows(read(html), c);
    // a market of the user's is marked as one, a rejected token's as that
    assert.equal((html.match(/market-mark yours/g) || []).length, c.markets.filter(m => m.yours).length, c.name);
    assert.equal((html.match(/market-mark rejected/g) || []).length, c.markets.filter(m => m.mark && !m.yours).length, c.name);
  }
  for (const c of cases.accesses) {
    const html = accessHtml(c.access);
    for (const said of c.says) assert.ok(read(html).includes(said), `${c.state}: ${said}`);
    // a button only where the plugin gives one; nothing at all otherwise
    assert.equal(/data-grant/.test(html), Boolean(c.access.button), c.state);
    if (!c.access.text) assert.equal(html, '', c.state);
  }
});

test('a link the plugin answered is a link only where it is an address of a site, and says where it leads', () => {
  assert.match(linkHtml('BTC\'s terms', 'https://btc-issuer.example/token/btc/terms'), /<a class="terms-link" href="https:\/\/btc-issuer\.example\/token\/btc\/terms" target="_blank" rel="noopener">BTC&#39;s terms ↗<\/a> <small class="link-address">https:\/\/btc-issuer\.example\/token\/btc\/terms<\/small>/);
  assert.ok(!/<a /.test(linkHtml('Terms', 'btc-issuer /token/btc/terms')));
  assert.ok(!/<a /.test(linkHtml('Terms', 'javascript:alert(1)')));
  assert.equal(linkHtml('Terms', ''), '');
});

test('every ticket says what the plugin lays out and estimates', () => {
  assert.ok(cases.forms.length >= 20);
  for (const c of cases.forms) {
    const parts = estimateParts({ ok: true, value: c.estimate });
    const text = read(formHtml('a-form', c.form)) + (c.form.problem ? '' : ` ${read(parts.html)} ${parts.available} ${parts.action}`);
    shows(text, c);
    if (!c.form.problem) assert.ok(text.includes(AVAILABLE), c.name);
    // a ticket that cannot be filled in has no field and nothing to send
    else assert.ok(!/<input|type="submit"/.test(formHtml('a-form', c.form)), c.name);
  }
});

// A stand-in for a form's elements: each has a name, a value and the default it opened with.
const elements = (form, typed = {}) => form.fields.map(f => ({ name: f.name, value: f.name in typed ? typed[f.name] : f.value, dataset: { default: f.value } }));
test('what is in a ticket\'s fields goes back to the plugin as typed, and a default the user did not touch is the plugin\'s own', () => {
  const pointed = cases.forms.find(c => c.name.startsWith('an ask pointed at')).form;
  // untouched: the level's own ticks stand; the size as typed, with no zero put before its point
  let els = elements(pointed, { amount: ' .1 ' });
  let d = formDraft(pointed, fieldValues(els), typedValues(els));
  assert.deepEqual([d.kind, d.side, d.ticks, d.price, d.amount], ['limit', true, 651, '65100', '.1']);
  assert.deepEqual(typedValues(els), { amount: ' .1 ' });
  // typed over: the price is read as typed
  els = elements(pointed, { price: '65,200' });
  d = formDraft(pointed, fieldValues(els), typedValues(els));
  assert.deepEqual([d.ticks, d.price], [0, '65,200']);
  // a token is named as typed: the plugin reads the number
  const made = cases.forms.find(c => c.name.startsWith('a new market')).form;
  els = elements(made, { token: ' 12 ', amount: '1' });
  d = formDraft(made, fieldValues(els), typedValues(els));
  assert.deepEqual([d.token, d.token_text, d.other, d.other_text, d.amount, d.lot, d.price], [0, '12', 0, '3', '1', '0.0001', '100']);
  // what the user typed stays when the ticket is laid out again (the other side): a field they did not touch takes the new default
  const sell = cases.forms.find(c => c.name.startsWith('a limit sell at its default')).form;
  const again = formHtml('spot-form', sell, { kept: { amount: '.1' } });
  assert.match(again, /name="amount" inputmode="decimal" value="\.1" data-default=""/);
  assert.match(again, /name="price" inputmode="decimal" value="68200" data-default="68200"/);
  assert.match(again, /class="active" data-side="sell">Sell</);
});

test('the market\'s figures are the plugin\'s texts', () => {
  const text = read(marketRowHtml(cases.market));
  for (const said of cases.market_says.slice(1)) assert.ok(text.includes(said), `${said} in ${text}`);
  // the spread has its token and ONE percent sign
  assert.equal((cases.market.spread_text.match(/%/g) || []).length, 1);
});

test('what is said of what happened is the plugin\'s text: a receipt, a collecting, the line of news (with how long ago, by the page\'s clock)', async () => {
  const app = await readFile(new URL('../src/app.js', import.meta.url), 'utf8');
  assert.ok(app.includes('toast(receipt.text)') && app.includes('toast(done.text)'));
  // no wording of a receipt or of a collecting is left in the page
  assert.ok(!/applied in block|applied \(|Looked at|sending…`/.test(app));
  for (const c of cases.said.filter(c => c.what === 'liveness')) {
    const l = { ...c.state, text: c.says[0] };
    const line = livenessLine(l, 2100);
    assert.equal(line.state, c.state.state);
    assert.equal(line.text, c.state.state === 'off' ? c.says[0] : `${c.says[0]} · 2 s ago`);
  }
  const fresh = { state: 'fresh', head: 120, text: 'T' };
  assert.equal(livenessLine(fresh, 75000).text, 'T · 1 min 15 s ago');
  // the state is the plugin's: the page judges nothing by its own clock
  assert.equal(livenessLine(fresh, 999999).state, 'fresh');
  assert.equal(livenessLine(null, 0).state, 'off');
});

test('the history shows a row\'s title, role, note, price and what moved', () => {
  const row = { kind: 1, when: '2026-12-02 10:00:00', pair: 'BTC/USD', title: 'Bought', role: 'taker', note: 'market order', price: '65,000', paid: '65 USD', received: '0.001 BTC', block: 12 };
  const text = read(historyHtml([row, { ...row, price: '', paid: '', block: 0 }]));
  for (const said of ['2026-12-02 10:00:00', 'BTC/USD', 'Bought', 'taker', 'market order', '65,000', '65 USD', '0.001 BTC', '12', '—']) assert.ok(text.includes(said), said);
});

test('the page keeps nothing of its own for the user: what was sent is the plugin\'s record (kept by the host), drawn as given', async () => {
  const text = read(sentHtml([{ text: 'Buy BTC: applied in block 12', id: 'abcd', time: 1, when: '2026-12-02 10:00:00' }]));
  for (const said of ['Buy BTC: applied in block 12', 'abcd', '2026-12-02 10:00:00 UTC']) assert.ok(text.includes(said), said);
  assert.ok(read(sentHtml([])).includes('Nothing sent from this device yet'));
  for (const file of ['app.js', 'draw.js', 'charts.js', 'links.js']) {
    const source = await readFile(new URL(`../src/${file}`, import.meta.url), 'utf8');
    assert.ok(!/localStorage|indexedDB|document\.cookie/i.test(source), file);
    // sessionStorage: the two items of ONE visit to the sign-in page or the wallet, in app.js only
    const session = [...source.matchAll(/sessionStorage\.\w+\('([^']+)'/g)].map(m => m[1]);
    assert.deepEqual([...new Set(session)].sort(), file === 'app.js' ? ['relay-draft', 'relay-sent-to-sign-in'] : [], file);
  }
  const app = await readFile(new URL('../src/app.js', import.meta.url), 'utf8');
  assert.ok(app.includes("exchange.attempt('recent'"));
});
