// The exchange's page: a VIEW of the exchange's client plugin
// (`/client/client-plugin.wasm`, through `clientPlugin()` of common-lib).
//
// It draws what the plugin answers and tells it what the user did. It holds
// no credential, makes no request of its own (no fetch, no GraphQL, no REST,
// no legacy supervisor) and no timer asks for anything: what is shown
// changes when the plugin says so (`market_changed`, `book_changed`,
// `executed`, `positions_changed`, `funds_changed`).
//
// Every figure and every word of what is the exchange's is the plugin's: a
// ticket is the plugin's `form` (what it asks, with which defaults), drawn by
// draw.js; `estimate(draft)` says what it would do (or why not) and
// `place(draft)` sends it; a row of the user's own comes with its words and
// with what can be done to it; a receipt, a collecting and the line of news
// come as the text to show. The terminal draws the same answers, so both say
// the same of the same state. Nothing on the screen is changed from a reply.
//
// What this file computes: the two SVG charts' geometry, the book's depth
// bars and change flashes.
import * as lib from '/common/common-lib.js';
import { accessHtml, issuersHtml, empty, estimateParts, fieldValues, formDraft, formHtml, historyHtml, livenessLine, loansHtml, marketRowHtml, ordersHtml, positionHtml, sentHtml, shareHtml, typed, typedValues, u64, safeText as esc } from './draw.js';
import { bars, chartWindow, depthBounds, CANDLE_INTERVALS, CANDLE_ZOOMS } from './charts.js';
import { account, accountRoute, accountText, cameBackFromWallet, resumeAfterWallet, failureText, initialMarket, marketUrl, thisApp, viewUrl, walletAccount, walletPage } from './links.js';

// ---- THE HOST: the one place this page touches common-lib
// (packages/user/Supervisor/DOCK-APPS.md). The same page runs in a frame of
// the dock and on a host of its own; the library knows which.
/** This app's client plugin: the page reaches its own plugin and no other. */
const exchange = lib.clientPlugin();
/** Who is signed in, and the rounds that change it (the dock's, in the dock). */
const who = lib.account;
/**
 * A call that failed because the person must decide in ANOTHER app's own
 * page (a deposit: the wallet's): `{ app, sentence, hop }`, else null. The
 * library's: the page reads no request's id and builds no address. In the
 * dock it is never non-null: the dock shows that app's page on top and the
 * call is answered afterwards.
 */
const needsUser = error => lib.needsUser(error);
/** On the person's press: what they had entered is kept, the library is told where to go, and goes. */
function proceed(need, resume) {
  rememberDraft(resume);
  exchange.proceed(need);
}
const $ = selector => document.querySelector(selector);
const first = (n, after = null) => ({ first: n, after, last: null, before: null });
const last = (n, before = null) => ({ first: null, after: null, last: n, before });
const side = () => ({ rows: [], more: false, shown: 14, expanded: false });
const ownLists = () => ({ orders: [], stops: [], loans: [], lending: [], liquidity: [], more: {} });
const state = {
  user: null, accounts: [], market: null, m: null, catalog: [], catalogMore: null, catalogRead: false,
  side: 'buy', type: 'market', ticket: 'spot', orderTab: 'orders', pending: false,
  chart: 'price', interval: 5, depthRange: 2, candleCount: 60, bookView: 'orders',
  book: { true: side(), false: side() }, trades: [], tradesFor: null, candles: new Map(),
  own: ownLists(), funds: new Map(), reserved: new Map(), tokens: new Map(), extraAssets: new Set(),
  fundsToken: null, accountTab: 'assets', collect: null, positions: { rows: [], more: null, read: false, loading: false, scope: '' },
  epoch: 0, hostState: null, view: 'trade', lendBase: false,
  history: { rows: [], more: null, read: false, loading: false, scope: null }, liveness: null, heardAt: 0,
};
let toastTimer, previousDepth = new Map(), previousChartSignature = '', previousTapeSignature = '';
const key = v => String(v ?? '');
// What an exchange with no market yet says, wherever a market would be shown.
const FIRST_MARKET = {
  heading: 'No market yet',
  chart: 'No market yet. A price chart appears here once there is one.',
  steps: 'To start one: deposit the two tokens you want traded against each other, then choose Markets and create the market.',
  ticket: 'Deposit a token first (the Deposit tab), then create a market under Markets.',
  list: 'No market yet. Deposit two tokens, then create the first market here.',
};
// THE (i) BESIDE A SYMBOL: where a token is shown by its registered symbol, the wallet says what stands beside it
// on request (the issuer's name of the token: `Token.note`, the wallet's word). Nothing where the wallet gives none.
const tokenNote = t => t?.note ? ` <button type="button" class="info" aria-label="About this token" data-tip="${esc(t.note)}: the name its issuer gave it.">i</button>` : '';
const live = () => state.m && key(state.m.id) === key(state.market) ? state.m : null;
const coin = t => `<span class="coin ${t.symbol === 'BTC' ? 'coin-btc' : t.symbol === 'USD' ? 'coin-usd' : 'coin-other'}">${t.symbol === 'BTC' ? '₿' : t.symbol === 'USD' ? '$' : esc(t.symbol.replace('#', '').slice(0, 1))}</span>`;
// Every draft the plugin is asked about or sent is made here: its four texts
// are what was typed (amounts.js `typed`), never a figure the page made of it.
const draft = (kind, fields = {}) => { const d = { kind, market: u64(state.market || 0), side: false, price: '', ticks: 0, amount: '', second: '', owned: 0, token: 0, other: 0, lot: '', token_text: '', other_text: '', ...fields }; for (const text of ['price', 'amount', 'second', 'lot']) d[text] = typed(d[text]); return d; };
const rememberTokens = m => { for (const t of [m.base, m.quote]) state.tokens.set(key(t.id), t); };
const knownTokens = () => [...state.tokens.values()].sort((a, b) => a.id - b.id);
// The tokens the person's WALLET holds something of (the plugin's `wallet_tokens`, under their read grant, used on
// this device): what there is to deposit before any market's tokens are known. Nobody is asked by reading it.
async function readWalletTokens() {
  if (!state.user) return;
  const got = await exchange.attempt('wallet_tokens', {});
  if (!got.ok) return;
  let fresh = false;
  for (const t of got.value) { if (!state.tokens.has(key(t.id))) fresh = true; state.tokens.set(key(t.id), t); }
  if (fresh && ['deposit', 'withdraw'].includes(state.ticket)) await renderTicket({ keep: true });
}
const token = id => state.tokens.get(key(id)) || { id: Number(id), symbol: 'Unknown token', precision: 0 };
const catalogMarkets = () => { const rows = new Map(state.catalog.map(m => [key(m.id), m])); if (state.m) rows.set(key(state.m.id), state.m); return [...rows.values()].sort((a, b) => Number(BigInt(a.id) - BigInt(b.id))); };

function toast(text, type = '') {
  clearTimeout(toastTimer);
  $('#toast').textContent = text;
  $('#toast').className = type;
  $('#toast').hidden = false;
  if (type !== 'pending') toastTimer = setTimeout(() => { $('#toast').hidden = true; }, type === 'error' ? 12000 : 5500);
}
function setPending(pending) {
  state.pending = pending;
  document.querySelectorAll('button[type="submit"], button[data-action], button[data-row-action], #collect, #continue-collect').forEach(button => { button.disabled = button.closest('#market-search-form,#asset-search-form') ? pending : pending || !state.user || button.dataset.locked === 'true'; });
  document.querySelectorAll('#market-select,[data-select-market],[data-open="create"]').forEach(control => { control.disabled = pending; });
}

// ---- who is signed in: the library says (`account`); signing in,
// switching and signing out are its rounds. In the dock they are the dock's
// and this page stays; on a host of its own they are visits, and what was
// entered is kept across them.
async function readSession() {
  await who.ready;
  state.user = who.current || null;
  const listed = who.accounts;
  state.accounts = state.user && !listed.includes(state.user) ? [state.user, ...listed] : listed;
  renderAccount();
}
function signIn() { rememberDraft(); who.signIn(); }
function renderAccount() {
  $('#account-name').innerHTML = state.user ? account(state.user) : 'Sign in';
  $('#account-identity').innerHTML = state.user ? account(state.user) : 'Your Psibase account';
  $('#balance-account').innerHTML = state.user ? account(state.user) : 'Sign in';
  $('#account-view-app').innerHTML = $('#account-view-app2').innerHTML = account(thisApp(), { app: true });
  $('#account-view-user').innerHTML = state.user ? account(state.user) : 'you';
  $('#logout').hidden = !state.user;
  $('#connect-account').textContent = state.user ? 'Connect another' : 'Sign in';
  $('#account').innerHTML = state.accounts.map(name => `<option value="${esc(name)}">${esc(accountText(name))}</option>`).join('') || '<option value="">No account connected</option>';
  $('#account').value = state.user || '';
  for (const [id, path] of [['#wallet-link', '/'], ['#wallet-history-link', '/history'], ['#wallet-settings-link', '/settings']]) $(id).href = walletPage(path);
  renderRecentActions();
}

// ---- commands: a receipt says the block; the screen changes by events
// What is said of a transaction that was applied is the plugin's (`Receipt.text`).
async function run(command) {
  if (state.pending) return null;
  setPending(true);
  toast('Sending…', 'pending');
  try {
    const receipt = await command();
    toast(receipt.text);
    if ($('#modal').open) $('#modal').close();
    renderRecentActions();
    return receipt;
  } catch (error) { toast(error.message || String(error), 'error'); return null; }
  finally { setPending(false); }
}
const place = d => run(() => exchange.call('place', { draft: d }));

// ---- reads. Each is asked again when the plugin says what it shows changed.
async function loadMarkets(more = false) {
  const got = await exchange.attempt('markets', { page: first(100, more ? state.catalogMore : null) });
  if (!got.ok) { refused(got.error); return; }
  takeMarkets(got.value, more);
}
function takeMarkets(found, more = false) {
  const rows = more ? state.catalog : [];
  for (const { node } of found.edges) { rememberTokens(node); if (!rows.some(m => key(m.id) === key(node.id))) rows.push(node); }
  state.catalog = rows; state.catalogMore = found.pageInfo.hasNextPage ? found.pageInfo.endCursor : null; state.catalogRead = true;
  renderMarketSelect(); renderMarketList();
}
// A read the node refused because nobody is signed in: the exchange's host
// is not public, so a visitor is told to sign in (the page goes nowhere by itself).
function refused(error) {
  if (state.user) { toast(error.message, 'error'); return; }
  $('#connection-banner').innerHTML = 'Sign in to use the exchange: its markets are shown to signed-in accounts. <button class="button small subtle" data-connect>Sign in</button>';
  $('#connection-banner').hidden = false;
}
async function openMarket(id) {
  const epoch = ++state.epoch;
  const got = await exchange.attempt('open', { market: u64(id) });
  if (epoch !== state.epoch) return false;
  if (!got.ok) { if (!state.user && got.error.source === 'host') refused(got.error); else toast(got.error.message, 'error'); return false; }
  await showOpened(got.value);
  return true;
}
// A market the plugin opened (and now follows) becomes the one on screen.
async function showOpened(market) {
  state.market = key(market.id); state.m = market; rememberTokens(market);
  state.book = { true: side(), false: side() }; state.trades = []; state.tradesFor = null; state.own = ownLists(); state.reserved = new Map(); state.collect = null;
  previousDepth = new Map(); previousChartSignature = ''; previousTapeSignature = '';
  $('#ticket-content').dataset.ready = '';
  render();
  await Promise.all([readBook(), readOwn(), readFunds()]);
  if (!$('#trade-view').hidden) { if (state.bookView === 'trades') readTrades(); if (state.chart === 'price') readCandles(); }
}
async function readMarket() {
  if (!state.market) return;
  const id = state.market, got = await exchange.attempt('market', { id: u64(id) });
  if (!got.ok || id !== state.market) return;
  state.m = got.value; rememberTokens(got.value); render();
}
async function readBook() {
  const id = state.market; if (!id) return;
  for (const bid of [true, false]) {
    const held = state.book[bid], rows = []; let after = null, more = false;
    // The first rows are the plugin's own; a deeper page is one read a call.
    do {
      const got = await exchange.attempt('book', { market: u64(id), bid, page: first(100, after) });
      if (id !== state.market) return;
      if (!got.ok) break;
      rows.push(...got.value.edges.map(e => e.node)); more = got.value.pageInfo.hasNextPage; after = got.value.pageInfo.endCursor;
    } while (more && held.expanded && rows.length < held.shown);
    held.rows = rows; held.more = more;
  }
  if (live()) { renderBook(); renderChart(); }
}
async function readTrades() {
  const id = state.market; if (!id) return;
  const got = await exchange.attempt('trades', { market: u64(id), page: first(35) });
  if (!got.ok || id !== state.market) return;
  state.trades = got.value.edges.map(e => e.node); state.tradesFor = id; renderTape();
}
async function readCandles({ before = null } = {}) {
  const id = state.market, interval = state.interval, name = `${id}:${interval}`; if (!id) return;
  const held = state.candles.get(name);
  if (held?.loading) return;
  state.candles.set(name, { ...held, loading: true });
  const got = await exchange.attempt('candles', { market: u64(id), interval, page: last(state.candleCount, before) });
  const revision = (held?.revision || 0) + 1;
  if (got.ok) { const page = bars(got.value); state.candles.set(name, { candles: page.candles, older: page.older, before, revision, error: null }); }
  else state.candles.set(name, { ...held, loading: false, revision, error: got.error.message });
  if (id === state.market && interval === state.interval && state.chart === 'price') renderChart();
}
async function readOwn() {
  const id = state.market; if (!id || !state.user) return;
  const market = u64(id), page = first(100);
  const [orders, stops, loans, lending, liquidity, reserved] = await Promise.all([
    exchange.attempt('orders', { market, page }), exchange.attempt('stops', { page }), exchange.attempt('loans', { market, page }),
    exchange.attempt('lending', { market, page }), exchange.attempt('liquidity', { market, page }), exchange.attempt('reserved', { market }),
  ]);
  if (id !== state.market) return;
  const rows = got => got.ok ? got.value.edges.map(e => e.node) : [], more = got => got.ok && got.value.pageInfo.hasNextPage;
  state.own = { orders: rows(orders), stops: rows(stops).filter(s => key(s.market) === id), loans: rows(loans), lending: rows(lending), liquidity: rows(liquidity),
    more: { orders: more(orders), stops: more(stops), loans: more(loans) } };
  state.reserved = new Map((reserved.ok ? reserved.value : []).map(r => [key(r.token.id), r]));
  if (!live()) return;
  renderOrders(); renderEarn(); updateEstimates();
  if ($('#account-dialog').open && state.accountTab === 'assets') renderBalances();
}
// The trading balances: what the exchange holds for the user. Read once,
// then kept by the plugin from what the exchange moves.
function assetTokens() {
  const ids = new Set(catalogMarkets().flatMap(m => [key(m.base.id), key(m.quote.id)]));
  for (const id of state.extraAssets) ids.add(id);
  if (state.fundsToken) ids.add(key(state.fundsToken));
  return [...ids].map(Number).sort((a, b) => a - b);
}
async function readFunds(only = null) {
  if (!state.user) return;
  const user = state.user, ids = only ?? assetTokens();
  for (let at = 0; at < ids.length; at += 16) {
    const got = await exchange.attempt('funds', { tokens: ids.slice(at, at + 16) });
    if (!got.ok || user !== state.user) return;
    for (const row of got.value) { state.funds.set(key(row.token.id), row); state.tokens.set(key(row.token.id), row.token); }
  }
  if ($('#account-dialog').open && state.accountTab === 'assets') renderBalances();
  if (state.view === 'account') renderAccountView();
  if (['deposit', 'withdraw'].includes(state.ticket)) updateFundsTicket(); else updateEstimates();
}
// The user's WALLET balance is the wallet's to tell (with the user's
// permission), through the wallet's plugin. THE ONE PLACE that asks: in a
// browser the wallet's plugin is not loaded for another app's page yet, so
// this answers null there and the page links to the wallet instead.
const walletBalances = new Map();
async function walletBalance(id) {
  const got = await exchange.attempt('wallet_balance', { token: Number(id) });
  walletBalances.set(key(id), got.ok ? got.value.text : null);
  return walletBalances.get(key(id));
}

// ---- drawing
function render() {
  renderMarketSelect(); renderMarketList();
  if (['deposit', 'withdraw'].includes(state.ticket) && !$('#ticket-content').dataset.ready) renderTicket();
  const m = live();
  if (!m) {
    // NOBODY HAS MADE A MARKET YET: a finished page that says what to do first, in the order it is done.
    // (Nothing of a market that is not there: no pair's names, no coin, no figures.)
    document.querySelectorAll('.base-symbol,.quote-symbol').forEach(el => { el.textContent = ''; });
    const coinMark = $('.pair-select>.coin'); if (coinMark) coinMark.hidden = true;
    if ($('#pair-subtitle')) $('#pair-subtitle').textContent = 'Nobody has made a market here yet';
    $('#depth-chart').innerHTML = `<div class="chart-empty" data-first-time>${FIRST_MARKET.chart}</div>`;
    $('#orders-content').innerHTML = empty(FIRST_MARKET.heading, FIRST_MARKET.steps);
    if (!$('#ticket-content').innerHTML) $('#ticket-content').innerHTML = empty(FIRST_MARKET.heading, FIRST_MARKET.ticket);
    return;
  }
  const b = m.base, q = m.quote;
  for (const selector of ['#ticker-price', '#book-mid-price', '#chart-price']) $(selector).textContent = m.price;
  $('.pair-select>.coin').outerHTML = coin(b);
  document.querySelectorAll('.base-symbol').forEach(el => { el.textContent = b.symbol; });
  document.querySelectorAll('.quote-symbol').forEach(el => { el.textContent = q.symbol; });
  $('#reserve-base-label').textContent = `${b.symbol} liquidity`;
  $('#reserve-quote-label').textContent = `${q.symbol} liquidity`;
  $('#ticker-base').textContent = m.base_reserve_text;
  $('#ticker-quote').textContent = m.quote_reserve_text;
  $('#ticker-levels').textContent = $('#book-spread').textContent = m.spread_text;
  $('#pair-subtitle').textContent = m.rules_text;
  $('#pair-subtitle').title = `Market #${m.id}: ${m.rules_text}. As of block ${m.block}.`;
  // What each token's issuer has a say over, and its terms: stated for whoever trades here.
  $('#pair-issuers').innerHTML = issuersHtml(m);
  $('#market-mode').textContent = m.mode;
  $('#market-mode').className = `market-mode ${m.funding_paused ? 'paused' : m.margin_enabled ? 'enabled' : 'spot-only'}`;
  $('#market-mode').title = m.no_credit || 'This book was funded with tokens eligible for protected margin lending.';
  const credit = String(!m.no_credit);
  if (!$('#ticket-content').dataset.ready || (state.ticket === 'margin' && $('#ticket-content').dataset.credit !== credit)) renderTicket();
  renderBook(); renderChart(); renderOrders(); renderEarn(); updateEstimates();
}
function renderMarketSelect() {
  const markets = catalogMarkets();
  const signature = markets.map(m => `${m.id}:${m.pair}`).join(',');
  if ($('#market-select').dataset.signature !== signature) {
    $('#market-select').innerHTML = markets.length ? markets.map(m => `<option value="${esc(m.id)}">${esc(m.base.symbol)} / ${esc(m.quote.symbol)} · #${esc(m.id)}</option>`).join('') : `<option value="">${state.catalogRead ? 'No market yet' : 'Loading markets…'}</option>`;
    $('#market-select').dataset.signature = signature;
  }
  $('#market-select').value = key(state.market);
}
// The list of markets IN THE PLUGIN'S ORDER (the user's markets lead it,
// where the user lets the exchange read their balances: worked out by the
// plugin on this device), each with the plugin's mark.
const listedMarkets = () => state.catalog.map(m => state.m && key(state.m.id) === key(m.id) ? { ...state.m, yours: m.yours, mark: m.mark } : m);
function renderAccess() { const el = $('#access-line'); el.innerHTML = accessHtml(state.access); el.hidden = !state.access?.text; }
async function readAccess() { const got = await exchange.attempt('access', {}); state.access = got.ok ? got.value : null; renderAccess(); await readWalletTokens(); if (['deposit', 'withdraw'].includes(state.ticket) && !knownTokens().length) renderTicket({ keep: true }); }
// The user pressed the button: the wallet asks them; then the list and
// the ticket are the plugin's to answer again. In the dock the wallet asks
// in its own frame and this call is answered afterwards. On a host of its
// own the wallet asks on its approval page: its sentence and one button
// are shown in the line, and on the way back the page asks again by itself.
async function grantAccess(from = null) {
  const got = await exchange.attempt('grant', {});
  if (!got.ok) {
    const need = needsUser(got.error);
    if (!need) { toast(failureText(got.error), 'error'); return; }
    // (Shown where the person pressed: in the ticket, or in the line under the market's name.)
    showNeed(from?.closest('[data-no-tokens]')?.querySelector('#funds-need') ?? $('#access-line'), need, { grant: true });
    return;
  }
  state.access = got.value; renderAccess();
  await readWalletTokens();
  const list = await exchange.attempt('markets', { page: first(100) }); if (list.ok) takeMarkets(list.value);
  await renderTicket({ keep: true });
}
// Where the person must decide in another app's page: that app's own
// sentence, as it said it, and ONE button. `resume`: what the page asks
// again when the person is back.
let waiting = null;
function showNeed(place, need, resume) {
  waiting = { need, resume };
  place.hidden = false;
  place.innerHTML = `<div class="need-user" data-need="${esc(need.app)}"><p>${esc(need.sentence)}</p><button type="button" class="button primary" data-proceed>Continue in ${need.app === 'tokens' ? 'your wallet' : esc(accountText(need.app))}</button></div>`;
}
function renderMarketList() {
  $('#market-list').innerHTML = listedMarkets().map(m => marketRowHtml(m, coin(m.base))).join('')
    || `<tr><td colspan="6" style="text-align:center;padding:35px;color:var(--muted)">${state.catalogRead ? FIRST_MARKET.list : 'Reading the markets…'}</td></tr>`;
  $('#more-markets').hidden = !state.catalogMore;
  $('#market-discovery-note').textContent = `${state.catalog.length} markets read${state.catalogMore ? ' · more available' : ''}. A market's figures here are as of when it was read; the open market is live. Open any market by its number.`;
}
function renderBook() {
  const m = live(); if (!m) return;
  const nextDepth = new Map();
  for (const bid of [false, true]) {
    const held = state.book[bid];
    let rows = held.rows.slice(0, held.shown);
    $(bid ? '#more-bids' : '#more-asks').hidden = !(held.rows.length > held.shown || held.more);
    // The depth bar: this level's running total against the deepest shown.
    const total = BigInt(rows.at(-1)?.total_base || 1) || 1n;
    if (!bid) rows = [...rows].reverse();
    const content = rows.map(l => {
      const id = `${m.id}:${bid}:${l.price_ticks}`, size = BigInt(l.size), before = previousDepth.get(id);
      nextDepth.set(id, size);
      const change = before !== undefined && before !== size ? (size > before ? 'depth-added' : 'depth-reduced') : '';
      const depth = String(BigInt(l.total_base) * 10000n / total / 100n);
      return `<div class="book-row ${change}" style="--depth:${depth}%" data-price="${esc(l.price)}" data-ticks="${esc(l.price_ticks)}" data-bid="${bid}" tabindex="0" role="button" aria-label="Set limit price ${esc(l.price)}" title="Cumulative depth: ${esc(l.total_base_text)} ${esc(m.base.symbol)}"><span>${esc(l.price)}</span><span>${esc(l.size_text)}</span><span>${esc(l.total_quote_text)}</span></div>`;
    }).join('');
    const el = $(bid ? '#bids' : '#asks'), atBest = bid ? el.scrollTop < 5 : el.scrollTop + el.clientHeight >= el.scrollHeight - 5;
    el.innerHTML = content || `<div class="empty-book"><strong>No open ${bid ? 'buy' : 'sell'} orders</strong><span>Market maker liquidity is available.</span></div>`;
    if (!bid && (atBest || !held.expanded)) el.scrollTop = el.scrollHeight;
  }
  const expanded = state.book.true.expanded || state.book.false.expanded, more = state.book.true.more || state.book.false.more;
  $('#book-page-note').textContent = expanded ? 'Deeper levels are as of when they were read; the nearest are live. Refresh depth to read all again.' : more ? 'Nearest orders shown · more depth available.' : '';
  previousDepth = nextDepth;
  renderTape();
}
function renderTape() {
  const m = live(); if (!m) return;
  $('#recent-trades').hidden = state.bookView !== 'trades';
  for (const selector of ['.book-columns', '#asks', '.book-mid', '.book-spread', '#bids', '.book-foot']) $(selector).hidden = state.bookView === 'trades';
  document.querySelectorAll('.book-pagination').forEach(el => { el.hidden = state.bookView === 'trades'; });
  if (state.bookView !== 'trades') return;
  const trades = state.tradesFor === state.market ? state.trades : [];
  const signature = `${state.market}:${trades[0]?.id}:${trades.length}`;
  if (signature === previousTapeSignature) return;
  previousTapeSignature = signature;
  $('#recent-trades').innerHTML = `<div class="trade-columns"><span>Price ${esc(m.quote.symbol)}</span><span>Size ${esc(m.base.symbol)}</span><span>Time (UTC)</span></div>${trades.map(t => `<div class="trade-print" title="${esc(t.kind)}"><span class="${t.sell ? 'side-sell' : 'side-buy'}">${esc(t.price)}</span><span>${esc(t.size)}</span><time>${esc(t.time)}</time></div>`).join('')}${trades.length ? '' : empty('No trades yet', 'Completed trades will appear here.', '↗')}`;
}
function renderChart() {
  const m = live(); if (!m || $('#trade-view').hidden) return;
  const b = m.base, q = m.quote;
  $('#chart-heading').textContent = state.chart === 'price' ? `${b.symbol} / ${q.symbol}` : 'Market depth';
  $('#chart-subtitle').textContent = state.chart === 'price' ? (state.interval === 86400 ? 'Daily candles · UTC' : state.interval === 3600 ? 'Hourly candles · UTC' : 'Trading prices') : 'Cumulative buy and sell liquidity';
  document.querySelector('.curve-label').textContent = state.chart === 'price' ? '' : 'BUY / SELL DEPTH';
  $('#depth-controls').hidden = state.chart !== 'depth'; $('#candle-resolution').hidden = state.chart !== 'price'; $('#candle-pagination').hidden = state.chart !== 'price';
  const foot = document.querySelectorAll('.chart-foot span'); foot[0].textContent = state.chart === 'price' ? '' : `−${state.depthRange}%`; foot[1].textContent = state.chart === 'price' ? (state.interval >= 3600 ? 'Times in UTC' : 'Trade volume') : 'Cumulative liquidity'; foot[2].textContent = state.chart === 'price' ? '' : `+${state.depthRange}%`;
  const rect = $('#depth-chart').getBoundingClientRect(), history = state.candles.get(`${m.id}:${state.interval}`);
  const levels = [...state.book.true.rows, ...state.book.false.rows];
  const signature = state.chart === 'price' ? `${m.id}:price:${state.interval}:${state.candleCount}:${history?.revision || 0}:${history?.before || ''}:${rect.width}:${rect.height}` : `${m.id}:depth:${state.depthRange}:${m.x}:${m.y}:${m.k}:${levels.map(l => `${l.bid}:${l.price_ticks}:${l.size}`).join(',')}:${rect.width}:${rect.height}`;
  if (signature === previousChartSignature) return;
  previousChartSignature = signature;
  if (state.chart === 'price') renderPriceChart(m, history); else renderDepthChart(m, levels);
}
// A chart's colours are style.css's tokens, read as it is drawn: the scheme the user chose (dark, light) is theirs.
function tone(name) { return getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim(); }
// SVG geometry only: no plotted Number is ever used for a transaction.
function renderDepthChart(m, levels) {
  const green = tone('green'), red = tone('red'), rule = tone('line'), axis = tone('line-strong'), mark = tone('chart-mark'), ink = tone('muted');
  const b = m.base, q = m.quote, x = Number(m.x), y = Number(m.y), k = Number(m.k);
  if (!x || !y || !k) return;
  const box = $('#depth-chart').getBoundingClientRect();
  const W = Math.max(280, box.width - 17), H = Math.max(210, box.height), left = 60, right = W - 22, top = 15, bottom = H - 29;
  const unit = 10 ** (b.precision - q.precision), mid = y / x * unit;
  const { low, high } = depthBounds(mid, state.depthRange);
  const resting = levels.map(l => ({ bid: l.bid, p: Number(l.price_ticks) * Number(m.quote_tick) / Number(m.base_lot) * unit, size: Number(l.size) }));
  const nativePrices = resting.map(l => l.p).filter(p => p >= low && p <= high);
  const range = high - low;
  const px = p => left + (p - low) / range * (right - left);
  const py = n => bottom - n * (bottom - top);
  const bids = [], asks = [];
  const bidPrices = [...new Set([mid, low, ...nativePrices.filter(p => p < mid), ...Array.from({ length: 49 }, (_, i) => mid - (mid - low) * i / 48)])].sort((a, b) => b - a);
  const askPrices = [...new Set([mid, high, ...nativePrices.filter(p => p > mid), ...Array.from({ length: 49 }, (_, i) => mid + (high - mid) * i / 48)])].sort((a, b) => a - b);
  for (const priceLow of bidPrices) bids.push({ p: priceLow, amount: Math.max(0, Math.sqrt(k / (priceLow / unit)) - x) + resting.filter(l => l.bid && l.p >= priceLow).reduce((sum, l) => sum + l.size, 0) });
  for (const priceHigh of askPrices) asks.push({ p: priceHigh, amount: Math.max(0, x - Math.sqrt(k / (priceHigh / unit))) + resting.filter(l => !l.bid && l.p <= priceHigh).reduce((sum, l) => sum + l.size, 0) });
  const max = Math.max(bids.at(-1).amount, asks.at(-1).amount, 1);
  const path = points => points.map((v, i) => `${i ? 'L' : 'M'}${px(v.p).toFixed(2)},${py(v.amount / max).toFixed(2)}`).join(' ');
  const bidPath = path(bids), askPath = path(asks);
  const maximumUnits = max / 10 ** b.precision;
  const axisDecimals = Math.min(b.precision, maximumUnits < .001 ? 8 : maximumUnits < 1 ? 6 : 3);
  const grid = [.25, .5, .75, 1].map(v => `<line x1="${left}" x2="${right}" y1="${py(v)}" y2="${py(v)}" stroke="${rule}" stroke-dasharray="2 5"/><text x="${left - 8}" y="${py(v) + 3}" fill="${ink}" font-size="9" text-anchor="end">${(max * v / 10 ** b.precision).toLocaleString(undefined, { maximumFractionDigits: axisDecimals })}</text>`).join('');
  const labels = [low, (low + mid) / 2, mid, (mid + high) / 2, high].map((p, i) => `<text x="${px(p)}" y="${H - 7}" fill="${ink}" font-size="9" text-anchor="${i === 0 ? 'start' : i === 4 ? 'end' : 'middle'}">${p.toLocaleString(undefined, { maximumFractionDigits: 0 })}</text>`).join('');
  $('#depth-chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Current buy and sell market depth"><defs><linearGradient id="bidFill" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${green}" stop-opacity=".21"/><stop offset="1" stop-color="${green}" stop-opacity=".015"/></linearGradient><linearGradient id="askFill" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${red}" stop-opacity=".19"/><stop offset="1" stop-color="${red}" stop-opacity=".015"/></linearGradient></defs>${grid}<path d="${bidPath} L${px(low)},${bottom} L${px(mid)},${bottom} Z" fill="url(#bidFill)"/><path d="${askPath} L${px(high)},${bottom} L${px(mid)},${bottom} Z" fill="url(#askFill)"/><path d="${bidPath}" stroke="${green}" fill="none" stroke-width="2"/><path d="${askPath}" stroke="${red}" fill="none" stroke-width="2"/><line x1="${px(mid)}" x2="${px(mid)}" y1="${top}" y2="${bottom}" stroke="${mark}" stroke-dasharray="3 5"/><line x1="${left}" x2="${right}" y1="${bottom}" y2="${bottom}" stroke="${axis}"/>${labels}<text x="${left}" y="8" fill="${ink}" font-size="8">${esc(b.symbol)}</text></svg>`;
}
function renderPriceChart(m, cache) {
  const b = m.base, page = cache?.candles || [], places = m.price_precision;
  const green = tone('green'), red = tone('red'), rule = tone('line'), mark = tone('chart-mark'), ink = tone('muted');
  // A fixed number of candles, the latest of the page, one slot each.
  const shown = chartWindow(page, state.candleCount), candles = shown.map(s => s.candle);
  $('#zoom-in-candles').disabled = state.candleCount === CANDLE_ZOOMS[0]; $('#zoom-out-candles').disabled = state.candleCount === CANDLE_ZOOMS.at(-1);
  $('#older-candles').hidden = !cache?.older;
  $('#older-candles').disabled = Boolean(cache?.loading);
  $('#latest-candles').hidden = !cache?.before;
  if (!candles.length) { $('#depth-chart').innerHTML = `<div class="chart-empty">${cache?.error ? 'Price history is unavailable: ' + esc(cache.error) : cache?.candles ? 'No trading candles in this period.' : 'Loading price history…'}</div>`; return; }
  const box = $('#depth-chart').getBoundingClientRect();
  const W = Math.max(280, box.width - 17), H = Math.max(210, box.height), left = 65, right = W - 22, top = 15, volumeBottom = H - 33, bottom = top + (volumeBottom - top) * .73, volumeTop = bottom + 13;
  const scale = 10 ** places, lo = Math.min(...candles.map(c => Number(c.low) / scale)), hi = Math.max(...candles.map(c => Number(c.high) / scale));
  const pad = Math.max((hi - lo) * .12, hi * .00002), low = lo - pad, high = hi + pad;
  const slotWidth = (right - left) / state.candleCount, slotOf = new Map(shown.map(s => [s.candle.time, s.slot]));
  const px = time => left + (slotOf.get(time) + .5) * slotWidth, py = p => bottom - (p - low) / (high - low) * (bottom - top);
  const width = Math.max(2, Math.min(18, slotWidth * .66));
  // Where time is missing between two candles, a mark says so in place of empty space.
  const gaps = shown.filter(s => s.gap).map(s => { const x = left + s.slot * slotWidth; return `<line x1="${x}" x2="${x}" y1="${top}" y2="${volumeBottom}" stroke="${mark}" stroke-dasharray="1 4"><title>No trades before ${esc(s.candle.label)}</title></line>`; }).join('');
  const axisPrice = p => p > 0 && p < .000001 ? p.toExponential(3) : p.toLocaleString(undefined, { maximumFractionDigits: Math.min(18, Math.max(2, -Math.floor(Math.log10(hi)) + 3)) });
  const lines = [0, .25, .5, .75, 1].map(f => { const p = low + (high - low) * f, y = py(p); return `<line x1="${left}" x2="${right}" y1="${y}" y2="${y}" stroke="${rule}" stroke-dasharray="2 5"/><text x="${left - 8}" y="${y + 3}" text-anchor="end" font-size="9" fill="${ink}">${axisPrice(p)}</text>`; }).join('');
  const bodies = candles.map(c => { const x = px(c.time), o = Number(c.open) / scale, h = Number(c.high) / scale, l = Number(c.low) / scale, close = Number(c.close) / scale, color = c.close >= c.open ? green : red, y = Math.min(py(o), py(close)), height = Math.max(1.5, Math.abs(py(o) - py(close))); return `<g><title>${esc(c.label)} UTC · O ${esc(c.openText)} H ${esc(c.highText)} L ${esc(c.lowText)} C ${esc(c.closeText)}</title><line x1="${x}" x2="${x}" y1="${py(h)}" y2="${py(l)}" stroke="${color}" stroke-width="1.2"/><rect x="${x - width / 2}" y="${y}" width="${width}" height="${height}" rx=".6" fill="${color}" opacity="${c.complete ? 1 : .7}"/></g>`; }).join('');
  const labelled = [...new Set([candles[0], candles[Math.floor(candles.length / 2)], candles.at(-1)])], labelTimes = labelled.map(c => c.time);
  const labels = labelTimes.map((time, index) => `<text x="${px(time)}" y="${H - 9}" fill="${ink}" font-size="9" text-anchor="${labelTimes.length === 1 ? 'middle' : index === 0 ? 'start' : index === labelTimes.length - 1 ? 'end' : 'middle'}">${esc(labelled[index].label)}</text>`).join('');
  const close = Number(candles.at(-1).close) / scale;
  const busiest = candles.reduce((most, c) => c.volume > most.volume ? c : most), maxVolume = busiest.volume > 1n ? busiest.volume : 1n;
  const volumeBars = candles.map(c => { const height = Number(c.volume) / Number(maxVolume) * (volumeBottom - volumeTop), color = c.close >= c.open ? green : red; return `<rect x="${px(c.time) - width / 2}" y="${volumeBottom - height}" width="${width}" height="${Math.max(1, height)}" fill="${color}" opacity=".33"><title>${esc(c.volumeText)} ${esc(b.symbol)}</title></rect>`; }).join('');
  const volumeAxis = `<line x1="${left}" x2="${right}" y1="${volumeTop}" y2="${volumeTop}" stroke="${rule}"/><text x="${left - 8}" y="${volumeTop + 8}" text-anchor="end" font-size="8" fill="${ink}">${esc(busiest.volumeText)}</text><text x="${left + 5}" y="${volumeTop + 10}" font-size="8" fill="${ink}">Volume ${esc(b.symbol)}</text>`;
  $('#depth-chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${state.interval === 86400 ? 'Daily' : state.interval === 3600 ? 'Hourly' : state.interval + '-second'} trading candlesticks">${lines}<line x1="${left}" x2="${right}" y1="${py(close)}" y2="${py(close)}" stroke="${ink}" stroke-dasharray="3 5" opacity=".5"/>${gaps}${bodies}${volumeAxis}${volumeBars}${labels}</svg>`;
}

// ---- tickets. Each is the plugin's `form` (what it asks, in which words,
// with which defaults), drawn by draw.js; what is in its fields goes back as
// typed (`formDraft`) to `estimate` and `place`.
const forms = new Map(), rounds = new Map();
const connectPrompt = (heading, text) => `<div class="ticket-body"><div class="wallet-empty"><span>◎</span><h3>${esc(heading)}</h3><p>${esc(text)}</p><button class="button primary" data-connect>Sign in</button></div></div>`;
async function askForm(asked) {
  const got = await exchange.attempt('form', { draft: asked });
  return got.ok ? got.value : { kind: asked.kind, title: '', sides: [], kinds: [], fields: [], parts: [], note: '', problem: got.error.message, draft: asked };
}
// Two layouts of one shape differ in words and defaults only: the form on
// the page is then changed where it stands, so that a field somebody is
// typing in is never taken from under them.
const shape = form => form.problem ? null : JSON.stringify([form.fields.map(f => f.name), form.sides.length, form.kinds.map(c => c.kind), form.parts]);
function patchForm(el, form) {
  el.dataset.kind = form.kind;
  el.querySelectorAll('[data-side]').forEach((button, i) => { button.textContent = form.sides[i]; button.classList.toggle('active', (i === 0) === form.draft.side); });
  el.querySelectorAll('[data-type]').forEach(button => button.classList.toggle('active', button.dataset.type === form.kind));
  for (const f of form.fields) {
    const field = el.elements.namedItem(f.name), label = field.closest('label');
    label.firstChild.nodeValue = f.label;
    // A field the user did not touch takes the new default.
    if (field.value === field.dataset.default) field.value = f.value;
    field.dataset.default = f.value;
    if (field.tagName === 'INPUT') { field.placeholder = f.placeholder; label.querySelector('.input-wrap span').textContent = f.unit; }
  }
  const submit = el.querySelector('button[type=submit]');
  if (submit && form.sides.length === 2 && form.kinds.length) submit.className = `button ${form.draft.side ? 'buy' : 'sell'}`;
  el.querySelector('.help-inline').textContent = form.note;
}
// A form into its place; what the user typed in the one it replaces stays,
// and so does the field they are in.
function putForm(place, id, form, options = {}) {
  const was = place.querySelector('form'), same = was?.id === id && options.keep !== false;
  if (same && shape(forms.get(id)) && shape(forms.get(id)) === shape(form)) { forms.set(id, form); patchForm(was, form); return refreshForm(was); }
  const kept = same ? typedValues(was.elements) : {}, focused = same && was.contains(document.activeElement) ? document.activeElement.name : '';
  forms.set(id, form);
  place.innerHTML = form.problem && !state.user ? connectPrompt(form.title, form.problem) : formHtml(id, form, { ...options, kept });
  if (focused) $('#' + id)?.elements?.namedItem(focused)?.focus();
  setPending(state.pending);
  return refreshForm($('#' + id));
}
// A form's estimate: the plugin's lines, or its words for why not.
async function refreshForm(el) {
  const form = forms.get(el?.id); if (!el || !form || form.problem || el.tagName !== 'FORM') return null;
  const round = (rounds.get(el.id) || 0) + 1; rounds.set(el.id, round);
  const values = fieldValues(el.elements), d = formDraft(form, values, typedValues(el.elements));
  const got = await exchange.attempt('estimate', { draft: d });
  if (rounds.get(el.id) !== round || !el.isConnected) return null;
  const parts = estimateParts(got, !values.amount);
  el.querySelector('[data-estimate]').innerHTML = parts.html;
  el.querySelector('[data-available]').textContent = parts.available;
  const submit = el.querySelector('button[type=submit]');
  if (submit) { if (parts.action) submit.textContent = parts.action; submit.dataset.locked = String(Boolean(parts.problem)); submit.disabled = state.pending || !state.user || Boolean(parts.problem); }
  return got;
}
const formDraftOf = el => formDraft(forms.get(el.id), fieldValues(el.elements), typedValues(el.elements));
let ticketRound = 0;
// The ticket panel: an order, a margin loan, a deposit or a withdrawal.
// `level`: a level of the book that was pointed at.
async function renderTicket({ level = null, keep = true } = {}) {
  $('#ticket-content').dataset.ready = '1';
  const funds = ['deposit', 'withdraw'].includes(state.ticket), m = live(), buy = state.side === 'buy';
  if (!funds && !m) return;
  const tokens = knownTokens();
  if (funds && !tokens.length) { await renderNoTokens(); return; }
  if (funds && !tokens.some(t => key(t.id) === key(state.fundsToken))) state.fundsToken = key(m?.quote.id ?? tokens[0]?.id ?? '');
  const asked = funds ? draft(state.ticket, { token: Number(state.fundsToken) || 0 })
    : level ? draft('level', { side: level.bid, ticks: u64(level.ticks) })
    : draft(state.ticket === 'margin' ? 'borrow' : state.type, { side: buy });
  const round = ++ticketRound, form = await askForm(asked);
  if (round !== ticketRound) return;
  // (A level pointed at: the plugin says the kind and the side of its ticket.)
  if (level) { state.type = form.draft.kind; state.side = form.draft.side ? 'buy' : 'sell'; }
  $('#ticket-heading').textContent = form.title;
  $('#ticket-content').dataset.credit = String(!m?.no_credit);
  const place = $('#ticket-content');
  if (funds) {
    const deposit = state.ticket === 'deposit';
    await putForm(place, 'funds-form', form, { keep, tokens, ids: { estimate: 'funds-estimate', available: deposit ? '' : 'funds-available' },
      submit: `<button class="button primary" type="submit" id="funds-send">${deposit ? 'Deposit' : 'Withdraw'}</button>`,
      more: `${deposit ? '<div class="available-row"><span>Wallet balance</span><strong id="wallet-balance">—</strong></div>' : ''}<div id="funds-need" hidden></div><p class="help-inline" id="funds-how">Your wallet asks you to approve it.</p>` });
    if (deposit) showWalletBalance(Number(state.fundsToken));
  } else if (state.ticket === 'margin') {
    await putForm(place, 'margin-form', form, { keep, ids: { estimate: 'order-estimate', available: 'ticket-available' },
      more: form.problem ? '<button type="button" class="button subtle" data-view="markets">Browse markets</button><p class="help-inline">You can still manage existing orders and repay existing positions below.</p>'
        : '<button class="button ghost" type="button" data-action="liquidate" style="margin-top:15px">Process liquidations</button><button class="button ghost" type="button" data-action="process" title="Execute stop orders whose trigger was reached" style="margin-top:8px">Process stop orders</button><button class="button ghost" type="button" data-action="renew" style="margin-top:8px">Renew lending term</button>' });
    lockRenew();
  } else await putForm(place, 'spot-form', form, { keep, ids: { estimate: 'order-estimate', available: 'ticket-available' } });
}
// THE FUNDS TICKET WITH NO TOKEN TO CHOOSE FROM (a first visit: no market's tokens are known, and the exchange has not
// been let see what the wallet holds): said plainly, with the one thing to do. Never a ticket for "token 0".
async function renderNoTokens() {
  const deposit = state.ticket === 'deposit', place = $('#ticket-content');
  $('#ticket-heading').textContent = deposit ? 'Deposit' : 'Withdraw';
  if (!state.user) { place.innerHTML = empty('Sign in first', 'Your tokens are shown once you are signed in.') + '<button type="button" class="button primary" data-connect>Sign in</button>'; return; }
  if (!deposit) { place.innerHTML = `<div data-no-tokens="withdraw">${empty('Nothing to withdraw', 'You have no trading balance here yet. What you deposit, and what your trades pay you, is withdrawn here.')}</div>`; return; }
  const access = state.access?.state;
  const asks = access === 'none' || access === undefined || access === 'off';
  place.innerHTML = `<div data-no-tokens="deposit">${access === 'granted'
    ? empty('Nothing to deposit yet', 'Your wallet holds no tokens. Once it does, they are listed here.')
    : access === 'refused'
      ? empty('Which token?', 'The exchange cannot see what your wallet holds. Open a market to deposit its tokens, or allow it in your wallet’s settings.')
      : empty('Which token?', 'The exchange lists the tokens your wallet holds once you let it see them. They are used on this device only.')}
    ${asks ? '<button type="button" class="button primary" data-grant data-grant-here>Show the tokens in my wallet</button>' : ''}<div id="funds-need" hidden></div></div>`;
}
// Whether a new lending term can start is the plugin's to say (its estimate of `renew`).
async function lockRenew() {
  const got = await exchange.attempt('estimate', { draft: draft('renew') }), renew = $('[data-action=renew]');
  if (!renew) return;
  const problem = got.ok ? got.value.problem : got.error.message;
  renew.dataset.locked = String(Boolean(problem)); renew.disabled = state.pending || Boolean(problem);
  renew.title = problem || 'Start a new 30-day lending term';
}
function updateEstimates() {
  for (const id of ['spot-form', 'margin-form', 'funds-form', 'lend-form', 'liquidity-form']) refreshForm($('#' + id));
  if ($('#modal').open) refreshForm($('#modal form'));
  if ($('[data-action=renew]')) lockRenew();
}
async function showWalletBalance(id) {
  const known = walletBalances.has(key(id)) ? walletBalances.get(key(id)) : await walletBalance(id);
  if ($('#wallet-balance') && Number(state.fundsToken) === id) $('#wallet-balance').innerHTML = known ? esc(known) : `<a href="${esc(walletPage('/token/' + id))}" target="_blank" rel="noopener">in your wallet ↗</a>`;
}
const updateFundsTicket = () => refreshForm($('#funds-form'));

// A deposit or a withdrawal: ONE call of the plugin, which asks the wallet
// for the transfer and sends one transaction. In the dock the call is
// answered after the person decided in the wallet's frame. On a host of its
// own the wallet's refusal names where they decide: its sentence and one
// button are shown, and on the way back the page asks again, the same.
async function moveFundsNow(d) {
  if (state.pending) return;
  if ($('#funds-need')) $('#funds-need').hidden = true;
  setPending(true); toast('Sending…', 'pending');
  const got = await exchange.attempt('place', { draft: d });
  setPending(false);
  if (got.ok) { toast(got.value.text); renderRecentActions(); return; }
  const need = needsUser(got.error);
  if (!need || !$('#funds-need')) { toast(failureText(got.error), 'error'); return; }
  $('#toast').hidden = true;
  showNeed($('#funds-need'), need, { funds: d });
}

// ---- the user's orders and positions of the open market
function renderOrders() {
  const m = live(); if (!m) return;
  if (!state.user) { $('#orders-content').innerHTML = empty('Your orders will appear here', 'Sign in to see your orders and positions.'); $('#order-count').textContent = '0'; $('#loan-count').textContent = '0'; return; }
  const { orders, stops, loans, more } = state.own, armed = stops.filter(s => s.status === 'armed');
  $('#order-count').textContent = String(orders.length + armed.length) + (more.orders || more.stops ? '+' : '');
  $('#loan-count').textContent = String(loans.length) + (more.loans ? '+' : '');
  const html = state.orderTab === 'loans' ? loansHtml(loans) : ordersHtml(orders, stops);
  const kind = state.orderTab === 'loans' ? 'loans' : 'orders', hasMore = kind === 'loans' ? more.loans : more.orders, olderStops = kind === 'orders' && more.stops;
  $('#orders-content').innerHTML = html + `<div class="stop-pagination">${hasMore ? `<button class="button small ghost" data-review-positions="${kind}">Review more ${kind === 'loans' ? 'margin positions' : 'orders'}</button>` : ''}${olderStops ? '<button class="button small ghost" data-review-positions="stops">Load older stop orders</button>' : ''}<button class="button small ghost" id="collect" title="Claims what your filled orders, liquidated loans and triggered stops pay, a bounded stretch at a time">Collect proceeds</button></div>`;
  setPending(state.pending);
}
// "Collect proceeds": nothing is claimed that was not asked for. One call
// looks at a bounded stretch of the user's rows; "Continue" goes on.
async function collect(cursor = '') {
  if (state.pending || !state.user) return;
  setPending(true); toast('Collecting proceeds…', 'pending');
  try {
    const done = await exchange.call('settle_all', { cursor });
    state.collect = done.next ? { next: done.next, user: state.user } : null;
    if (done.receipt) renderRecentActions();
    // What was looked at and claimed so far, in the plugin's words.
    toast(done.text);
  } catch (error) { toast(error.message || String(error), 'error'); }
  finally { setPending(false); renderCollect(); }
}
function renderCollect() {
  const more = state.collect && state.collect.user === state.user ? state.collect : null;
  $('#funding-progress').hidden = !more;
  if (more) $('#funding-progress-note').textContent = 'More of your positions may pay something. Each step looks at up to 16 of them and claims those that do, in one transaction.';
}
function renderEarn() {
  const m = live(); if (!m) return;
  const b = m.base, q = m.quote;
  $('#vault-stats').innerHTML = `<div class="vault-summary">${[m.vault_base_text, m.vault_quote_text].map((text, i) => `<div class="stat-cell"><small>${esc(i ? q.symbol : b.symbol)} cash available</small><strong>${esc(text)}</strong>${m.maturity_text ? `<small class="unit">term ends ${esc(m.maturity_text)}</small>` : ''}</div>`).join('')}</div>`;
  $('#relay-stats').innerHTML = `<div class="relay-summary"><div class="stat-cell"><small>${esc(b.symbol)} reserve</small><strong>${esc(m.base_reserve_text)}</strong></div><div class="stat-cell"><small>${esc(q.symbol)} reserve</small><strong>${esc(m.quote_reserve_text)}</strong></div></div>`;
  $('#lender-positions').innerHTML = state.own.lending.map((p, at) => shareHtml(p, 'lending', at)).join('') || '<span class="subtext">You have no lending balance in this market.</span>';
  $('#relay-position').innerHTML = state.own.liquidity.map((p, at) => shareHtml(p, 'liquidity', at)).join('') || '<span class="subtext">You have no market-making liquidity in this market.</span>';
  setPending(state.pending);
  // The two tickets of this screen, laid out once for a market and a vault.
  const laid = `${m.id}:${state.lendBase}:${m.no_credit}:${state.user || ''}`;
  if ($('#lend-ticket').dataset.laid !== laid) { $('#lend-ticket').dataset.laid = laid; renderEarnForms(); }
}
async function renderEarnForms() {
  const [lend, liquidity] = await Promise.all([askForm(draft('lend', { side: state.lendBase })), askForm(draft('add_liquidity'))]);
  putForm($('#lend-ticket'), 'lend-form', lend, { css: 'padded-form' });
  putForm($('#liquidity-ticket'), 'liquidity-form', liquidity, { css: 'padded-form', ids: { estimate: 'liquidity-preview' } });
}

// ---- dialogs: each a ticket of its own, estimated by the plugin
const MODAL_FORMS = { create_market: 'create-form', repay: 'repay-form' };
// A ticket in the dialog: a new market, or a row's (a repayment, lending
// taken back, liquidity removed), as the plugin lays it out for the row.
async function openModal(asked, { keep = false } = {}) {
  const form = await askForm(asked), id = MODAL_FORMS[form.kind] || 'shares-form';
  $('#modal-title').textContent = form.title;
  if (!$('#modal').open) $('#modal').showModal();
  return putForm($('#modal-content'), id, form, { keep, css: 'modal-form', ids: { estimate: 'modal-estimate' }, known: form.kind === 'create_market' ? knownTokens() : [] });
}
const showCreate = () => openModal(draft('create_market'));
// A row's own action: the plugin's ticket for it, sent, or opened where a
// figure is asked first.
const rowAction = action => action.form ? openModal(action.draft) : place(action.draft);

// ---- the account dialog
function renderBalances() {
  if (!state.user) { $('#balances').innerHTML = '<tr><td colspan="5">Sign in to view your assets.</td></tr>'; return; }
  const ids = assetTokens();
  $('#balances').innerHTML = ids.map(id => {
    const t = token(id), held = state.funds.get(key(id)), reserved = state.reserved.get(key(id)), wallet = walletBalances.get(key(id));
    return `<tr><td><div class="asset-name">${coin(t)}<div><strong>${esc(t.symbol)}${tokenNote(t)}</strong><small>${t.issuer ? `from ${account(t.issuer)}` : ''}</small></div></div></td><td>${wallet ? esc(wallet) : `<a href="${esc(walletPage('/token/' + id))}" target="_blank" rel="noopener">in your wallet ↗</a>`}</td><td>${held ? esc(held.held_text) : '—'}</td><td class="committed-amount">${reserved ? esc(reserved.text) + (reserved.more ? '+' : '') : '—'}</td><td><div class="balance-buttons"><button class="button ghost" data-funds="deposit" data-token="${esc(id)}">Deposit</button><button class="button ghost" data-funds="withdraw" data-token="${esc(id)}">Withdraw</button></div></td></tr>`;
  }).join('') || '<tr><td colspan="5">No assets yet: open a market, or find a token by its number.</td></tr>';
  $('#asset-page-note').textContent = `${ids.length} assets shown: the tokens of the markets this page has read, and those you looked up. Reserved is of the open market${live() ? ` (${live().pair})` : ''}.`;
  for (const id of ids) if (!walletBalances.has(key(id))) walletBalance(id).then(text => { if (text && $('#account-dialog').open) renderBalances(); });
}
async function findAsset(text) {
  // What was typed is the plugin's to read, or to refuse in its words.
  const found = await exchange.call('token_typed', { id: text }), id = found.id;
  state.tokens.set(key(id), found); state.extraAssets.add(key(id));
  await readFunds([id]); renderBalances();
  return found;
}
const positionCalls = { orders: 'orders', stops: 'stops', loans: 'loans', lenders: 'lending', liquidity: 'liquidity' };
const positionScope = () => `${state.user || ''}:${$('#position-kind').value}:${$('#position-market').value.trim()}`;
async function loadOwnPositions(more = false) {
  if (!state.user) return;
  const kind = $('#position-kind').value, filter = $('#position-market').value.trim(), view = state.positions;
  // (A market's number as typed is the plugin's to read, or to refuse.)
  const named = filter ? await exchange.attempt('market_typed', { market: filter }) : null;
  if (named && !named.ok) { toast(named.error.message, 'error'); return; }
  const scope = positionScope();
  if (!more || view.scope !== scope) Object.assign(view, { rows: [], more: null, read: false, scope });
  if (view.loading) return;
  view.loading = true; renderOwnPositions();
  const page = first(100, more ? view.more : null);
  const got = await exchange.attempt(positionCalls[kind], kind === 'stops' ? { page } : { market: u64(named?.value.id ?? 0), page });
  view.loading = false;
  if (scope !== positionScope()) return;
  if (got.ok) { view.rows.push(...got.value.edges.map(e => e.node)); view.more = got.value.pageInfo.hasNextPage ? got.value.pageInfo.endCursor : null; view.read = true; view.block = got.value.block; }
  else toast(got.error.message, 'error');
  renderOwnPositions();
}
function renderOwnPositions() {
  const view = state.positions, kind = $('#position-kind').value, filter = $('#position-market').value.trim();
  $('#position-page-note').textContent = view.loading ? 'Reading your positions…' : view.read ? `${view.rows.length} positions read${view.more ? ' · more available' : ''}${view.block ? ` · as of block ${view.block}` : ''}.` : 'Choose a position type and read your positions.';
  $('#more-positions').hidden = !view.more; $('#more-positions').disabled = view.loading;
  const shown = kind === 'stops' && filter ? view.rows.filter(row => key(row.market) === filter) : view.rows;
  if (kind === 'stops' && filter) $('#position-page-note').textContent += ' Stop orders are listed for all markets; this filter applies to the rows read.';
  $('#own-position-rows').innerHTML = shown.length ? `<table class="data-table"><thead><tr><th>Market</th><th>Position</th><th>Amount / status</th><th></th></tr></thead><tbody>${shown.map(row => positionHtml(row, view.rows.indexOf(row))).join('')}</tbody></table>` : view.read ? empty('No positions here', 'Choose another market or position type.') : '';
  setPending(state.pending);
}
function reviewPositions(kind, filter = key(state.market)) {
  $('#position-kind').value = kind; $('#position-market').value = kind === 'stops' ? '' : filter;
  $('#account-dialog').showModal(); selectAccountTab('positions');
}
// ---- "your account at this app" (/account): the trading balances and the history
function renderAccountView() {
  const asked = accountRoute(location.pathname, location.search)?.token;
  if (asked && !state.tokens.has(asked)) state.extraAssets.add(asked);
  const ids = assetTokens();
  $('#account-balances').innerHTML = !state.user ? '<tr><td colspan="5">Sign in to see what the exchange holds for you.</td></tr>' : ids.map(id => {
    const t = token(id), held = state.funds.get(key(id)), reserved = state.reserved.get(key(id));
    return `<tr data-account-token="${esc(id)}"${asked === key(id) ? ' class="asked-for"' : ''}><td><div class="asset-name">${coin(t)}<div><strong>${esc(t.symbol)}${tokenNote(t)}</strong><small>${t.issuer ? `from ${account(t.issuer)}` : ''}</small></div></div></td><td>${held ? esc(held.held_text) : '—'}</td><td class="committed-amount">${reserved ? esc(reserved.text) + (reserved.more ? '+' : '') : '—'}</td><td><a data-wallet-account href="${esc(walletAccount(id))}">this account in your wallet ↗</a></td><td><div class="balance-buttons"><button class="button ghost" data-funds="deposit" data-token="${esc(id)}">Deposit</button><button class="button ghost" data-funds="withdraw" data-token="${esc(id)}">Withdraw</button></div></td></tr>`;
  }).join('') || '<tr><td colspan="5">No trading balance yet: open a market, then deposit.</td></tr>';
  $('#account-balances-note').innerHTML = `${account(thisApp(), { app: true })} holds these for you in the token ledger ${account('tokens', { app: true })}, which is your wallet. Reserved is of the open market${live() ? ` (${esc(live().pair)})` : ''}.`;
  renderHistory();
}
const historyScope = () => `${state.user || ''}:${$('#history-market').value === 'open' ? key(state.market) : ''}`;
async function readHistory(more = false) {
  if (!state.user) return;
  const view = state.history, scope = historyScope();
  if (!more || view.scope !== scope) Object.assign(view, { rows: [], more: null, read: false, scope });
  if (view.loading) return;
  view.loading = true; renderHistory();
  const got = await exchange.attempt('history', { market: u64(scope.split(':')[1] || 0), page: first(100, more ? view.more : null) });
  view.loading = false;
  if (scope !== historyScope()) return;
  if (got.ok) {
    // (A row that arrived by its event while this was read is on top already and has no cursor: it is not added twice.)
    const have = new Set(view.rows.map(r => r.id).filter(Boolean));
    view.rows.push(...got.value.edges.map(e => e.node).filter(r => !have.has(r.id)));
    view.more = got.value.pageInfo.hasNextPage ? got.value.pageInfo.endCursor : null; view.read = true;
  } else toast(got.error.message, 'error');
  renderHistory();
}
// A new row of the user's history, whole, as it happens: put on top; nothing is read again.
function historyAdded(row) {
  const view = state.history, market = view.scope?.split(':')[1];
  if (!view.read || view.scope !== historyScope() || (market && key(row.market) !== market)) return;
  view.rows.unshift({ ...row, fresh: true });
  renderHistory();
}
function renderHistory() {
  const view = state.history;
  $('#history-rows').innerHTML = historyHtml(view.rows)
    || `<tr><td colspan="7">${!state.user ? 'Sign in to see your history.' : view.loading ? 'Reading…' : view.read ? 'Nothing yet: your trades, orders and the rest appear here as you make them.' : ''}</td></tr>`;
  $('#more-history').hidden = !view.more;
  $('#history-note').textContent = view.read ? `${view.rows.length} shown${view.more ? ', older ones below' : ''}.` : '';
}

// ---- is news of the chain arriving (the footer's line)
// The plugin says what it heard; the age counts up by this page's clock.
async function readLiveness() {
  const got = await exchange.attempt('liveness', {});
  if (got.ok) { state.liveness = got.value; state.heardAt = Date.now() - Number(got.value.quiet_ms ?? 0); }
  drawLiveness();
}
function drawLiveness() {
  const line = livenessLine(state.liveness, state.heardAt ? Date.now() - state.heardAt : 0), el = $('#liveness');
  if (el.textContent !== line.text) el.textContent = line.text;
  el.className = `liveness ${line.state}`; el.dataset.state = line.state; el.dataset.head = state.liveness?.head ?? '';
}

function selectAccountTab(tab) {
  state.accountTab = tab;
  for (const name of ['assets', 'positions', 'history', 'security']) $(`#account-${name}`).hidden = name !== tab;
  document.querySelectorAll('[data-account-tab]').forEach(el => el.classList.toggle('active', el.dataset.accountTab === tab));
  if (tab === 'assets') { renderBalances(); readFunds(); }
  if (tab === 'positions') { renderOwnPositions(); if (!state.positions.read || state.positions.scope !== positionScope()) loadOwnPositions(); }
  if (tab === 'history') renderRecentActions();
}
// What this account sent from this device: the plugin's own record (kept by
// the host, for the device), read when it is shown. The page keeps none.
async function renderRecentActions() {
  if (!$('#account-dialog').open || state.accountTab !== 'history') return;
  const got = state.user ? await exchange.attempt('recent', { page: first(100) }) : null;
  $('#recent-actions').innerHTML = sentHtml(got?.ok ? got.value.edges.map(e => e.node) : []);
}

// ---- IN THE DOCK the sections are in the page, not in a strip of this app's own (the dock's bar is the only bar:
// packages/user/Supervisor/DOCK-APPS.md, 3). A page that is not the top of its tab is the dock's frame (the node lets
// nobody else frame it): the list of sections leaves the header, which style.css then does not draw, and becomes the
// first thing in the page; on a phone the style makes it the tab bar at the bottom of the frame.
function sectionsIntoPage() {
  if (lib.ownsTab()) return;
  const sections = $('#sections'), page = document.querySelector('main');
  if (sections && page && sections.parentElement !== page) page.prepend(sections);
}
sectionsIntoPage();

// ---- moving about
function setView(view, { address = true } = {}) {
  state.view = view;
  for (const name of ['trade', 'lend', 'markets', 'account']) $(`#${name}-view`).hidden = name !== view;
  // The account view has an address of its own (/account), which the wallet links to.
  if (address && (view === 'account') !== !!accountRoute(location.pathname, location.search)) history.pushState(null, '', viewUrl(location.href, view));
  if (view === 'account') { renderAccountView(); readFunds(); if (!state.history.read || state.history.scope !== historyScope()) readHistory(); }
  document.querySelectorAll('[data-view]').forEach(button => button.classList.toggle('active', button.dataset.view === view));
  if (view === 'trade' && live()) { previousChartSignature = ''; renderChart(); if (state.bookView === 'trades') readTrades(); if (state.chart === 'price') readCandles(); }
}
async function selectMarket(id) {
  if (state.pending) return false;
  // What was typed is the plugin's to read, or to refuse in its words.
  const named = await exchange.attempt('market_typed', { market: String(id) });
  if (!named.ok) { toast(named.error.message, 'error'); return false; }
  if (!await openMarket(key(named.value.id))) return false;
  history.replaceState(null, '', marketUrl(location.href, state.market));
  if ($('#account-dialog').open) $('#account-dialog').close();
  setView('trade');
  return true;
}
async function showFunds(mode, id) {
  state.ticket = mode; state.fundsToken = key(id);
  document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === mode));
  if ($('#account-dialog').open) $('#account-dialog').close();
  setView('trade'); await renderTicket({ keep: false }); readFunds([Number(id)]);
  $('#ticket-content').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

// ---- a draft kept across a visit to the sign-in page (or the wallet)
function viewDraft() {
  const form = $('#ticket-content form');
  const fields = {}; if (form) for (const input of form.elements) if (input.name && input.type !== 'file') fields[input.name] = input.value;
  return { account: state.user, market: key(state.market || ''), ticket: state.ticket, type: state.type, side: state.side, fundsToken: state.fundsToken, fields, accountTab: state.accountTab, positionKind: $('#position-kind').value, positionMarket: $('#position-market').value, accountOpen: $('#account-dialog').open, chart: state.chart, interval: state.interval };
}
// `resume`: what the page asks again by itself when the person is back from another app's page.
function rememberDraft(resume = null) { try { sessionStorage.setItem('relay-draft', JSON.stringify({ ...viewDraft(), resume, at: Date.now() })); } catch {} }
function storedDraft() { try { return JSON.parse(sessionStorage.getItem('relay-draft') || 'null'); } catch { return null; } }
async function restoreDraft() {
  const kept = storedDraft(); sessionStorage.removeItem('relay-draft');
  // Somebody else's draft is not shown: a draft made signed out is anybody's.
  if (!kept || (kept.account && kept.account !== state.user)) return null;
  state.ticket = ['spot', 'margin', 'deposit', 'withdraw'].includes(kept.ticket) ? kept.ticket : 'spot';
  state.type = ['market', 'limit', 'stop'].includes(kept.type) ? kept.type : 'market';
  state.side = kept.side === 'sell' ? 'sell' : 'buy'; state.fundsToken = kept.fundsToken;
  if (CANDLE_INTERVALS.includes(kept.interval)) { state.interval = kept.interval; $('#candle-resolution').value = String(kept.interval); }
  if (['price', 'depth'].includes(kept.chart)) { state.chart = kept.chart; document.querySelectorAll('[data-chart]').forEach(el => el.classList.toggle('active', el.dataset.chart === kept.chart)); }
  document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === state.ticket));
  await renderTicket({ keep: false });
  const form = $('#ticket-content form');
  if (form) for (const [name, value] of Object.entries(kept.fields || {})) { const field = form.elements.namedItem(name); if (field && typeof value === 'string') field.value = value; }
  updateEstimates();
  if (['orders', 'stops', 'loans', 'lenders', 'liquidity'].includes(kept.positionKind)) $('#position-kind').value = kept.positionKind;
  if (typeof kept.positionMarket === 'string') $('#position-market').value = kept.positionMarket;
  if (kept.accountOpen && state.user) { $('#account-dialog').showModal(); selectAccountTab(kept.accountTab || 'assets'); }
  if (!kept.resume && (kept.account || Object.values(kept.fields || {}).some(Boolean))) toast('Your draft is as you left it. Review it before sending.');
  return kept;
}

// ---- what the host says about itself
function drawHostState(s) {
  state.hostState = s;
  const liveNow = s.status === 'live', banner = $('#connection-banner');
  if (!banner.querySelector('[data-connect]')) {
    banner.textContent = liveNow ? '' : s.status === 'starting' ? 'Starting…' : `What is shown may be behind: ${s.reason || s.status}.`;
    banner.hidden = liveNow;
  }
  $('#chain-status').innerHTML = `<i></i> ${liveNow ? 'Live' : s.status === 'starting' ? 'Starting' : esc(s.status)}${state.m ? ` · read at block ${esc(state.m.block)}` : ''}`;
  $('#chain-status').className = liveNow ? '' : 'offline';
}
async function readEverything() {
  await readSession();
  state.funds = new Map(); state.own = ownLists(); state.reserved = new Map(); walletBalances.clear(); state.collect = null; renderCollect();
  Object.assign(state.positions, { rows: [], more: null, read: false });
  // The list of markets and the market to show, in ONE read (`enter`): the
  // one the address or a kept draft names, else the first there is.
  const named = initialMarket(location.search, storedDraft()), epoch = ++state.epoch;
  const got = await exchange.attempt('enter', { market: u64(named || 0), page: first(100) });
  if (epoch !== state.epoch) return;
  if (!got.ok) refused(got.error);
  else {
    takeMarkets(got.value.markets);
    if (got.value.opened) await showOpened(got.value.opened);
    // (The named market does not exist: the first of the list instead.)
    else if (state.catalog[0]) await openMarket(key(state.catalog[0].id));
  }
  if (!state.market) render();
  $('#ticket-content').dataset.ready = ''; await renderTicket({ keep: false });
  const kept = await restoreDraft();
  // Back from the wallet's page: what was asked is asked again, once, the
  // same. The outcome is the plugin's answer now; the address proves nothing.
  // (Only what was kept within ten minutes, for this account: links.js. Kept longer ago, the form is as it was left
  // and the person presses again.)
  const after = resumeAfterWallet({ back: backFromWallet, kept, user: state.user, now: Date.now() });
  if (after) backFromWallet = false;
  if (after?.resume?.funds) moveFundsNow(after.resume.funds);
  else if (after?.resume?.grant) grantAccess();
  else if (after?.stale) toast('That was more than ten minutes ago. Check the form and press again.');
  Object.assign(state.history, { rows: [], more: null, read: false, scope: null });
  if (accountRoute(location.pathname, location.search)) setView('account', { address: false });
  readLiveness();
  readAccess();
}
// ---- shown to the person or not (packages/user/Supervisor/DOCK-APPS.md, "Shown or not")
// In the dock this page is kept while another app is in front, and news of the chain still arrives (a new head every
// block, every change of the book). `lib.dock.visible()` is the dock's word on whether anybody sees the page (the
// document's own says "visible" behind another app). While it is not shown NOTHING IS READ: what the news called for
// is noted, and each is read ONCE when the page is shown again.
const missed = new Set();
function whenShown(read) { if (lib.dock.visible()) read(); else missed.add(read); }
function readMissed() { const reads = [...missed]; missed.clear(); for (const read of reads) read(); }
function readExecuted() {
  if ($('#trade-view').hidden) return;
  if (state.bookView === 'trades') readTrades();
  if (state.chart === 'price' && !state.candles.get(`${state.market}:${state.interval}`)?.before) readCandles();
}
function readPositionsNews() { readOwn(); if ($('#account-dialog').open && state.accountTab === 'positions' && state.positions.read) loadOwnPositions(); }

let backFromWallet = false;
async function initialize() {
  // Subscribe first, then read: events are not replayed.
  // (Each read goes through `whenShown`: nothing is read for a page nobody is looking at.)
  exchange.on('market_changed', ({ market }) => { if (key(market) === state.market) whenShown(readMarket); });
  exchange.on('book_changed', ({ market }) => { if (key(market) === state.market) whenShown(readBook); });
  exchange.on('executed', ({ market }) => { if (key(market) === state.market) whenShown(readExecuted); });
  exchange.on('positions_changed', () => { whenShown(readPositionsNews); });
  exchange.on('funds_changed', () => { whenShown(readFunds); });
  exchange.on('access_changed', () => { whenShown(readAccess); });
  exchange.on('history_added', ({ row }) => historyAdded(row));
  // News of the chain, as the host delivers it: no request is made for it.
  exchange.on('head_changed', () => { whenShown(readLiveness); });
  lib.dock.onVisibility(visible => { if (visible) readMissed(); });
  // The age on the footer's line counts up by this clock: a display clock, nothing is asked on it. It stands still
  // while the page is not shown, and is drawn at once when it is shown again.
  lib.dock.every(1000, drawLiveness);
  window.addEventListener('popstate', () => setView(accountRoute(location.pathname, location.search) ? 'account' : 'trade', { address: false }));
  exchange.onState(drawHostState);
  exchange.onSession(() => { readEverything(); });
  who.on('change', () => { readSession(); });
  exchange.networkName().then(({ name }) => { if (name) $('#network-name').textContent = name.toUpperCase(); }).catch(() => {});
  $('#network-link').href = `${location.protocol}//${location.host.split('.').slice(1).join('.')}/`;
  // Back from the wallet's page (the path the plugin named): taken out of
  // the address; what it asked for is asked again below.
  const came = new URL(location.href);
  backFromWallet = cameBackFromWallet(came.search);
  if (backFromWallet) { came.searchParams.delete('funds'); history.replaceState(null, '', came.href); }
  // The page says where it is, so that the links the plugin answers (a
  // token's terms on its issuer's site) are whole addresses.
  await exchange.attempt('at', { origin: location.origin });
  await readEverything();
}

$('#account-button').addEventListener('click', () => { if (!state.user) { signIn(); return; } renderAccount(); $('#account-dialog').showModal(); selectAccountTab(state.accountTab); });
$('#connect-account').addEventListener('click', () => signIn());
$('#logout').addEventListener('click', () => { who.signOut(); });
$('#account').addEventListener('change', () => { const chosen = $('#account').value; if (chosen && chosen !== state.user) { rememberDraft(); who.switchTo(chosen); } });
// Coming back to the tab (from the wallet, or the sign-in page in another
// tab) is the user's act, not a timer: who is signed in and the trading
// balances are asked again, since a transfer made elsewhere is told to nobody.
window.addEventListener('focus', () => { if (!state.pending) who.refresh().then(() => readSession()).then(() => readFunds()); });

document.addEventListener('click', async event => {
  if (event.target.closest?.('[data-grant]')) { event.preventDefault(); await grantAccess(event.target.closest('[data-grant]')); return; }
  if (event.target.closest('[data-proceed]') && waiting) { proceed(waiting.need, waiting.resume); return; }
  const button = event.target.closest('button,[data-price]'); if (!button) return;
  const d = button.dataset;
  if (state.pending && (d.ticket || d.type || d.side || d.price || d.selectMarket || d.funds || d.open === 'create' || 'connect' in d || d.rowAction || d.reviewPositions)) return;
  if (d.reviewPositions) { reviewPositions(d.reviewPositions); return; }
  if (button.id === 'collect') { await collect(); return; }
  if ('connect' in d) { signIn(); return; }
  if ('accountClose' in d) { $('#account-dialog').close(); if (!d.view) return; }
  if (button.id === 'more-history') { await readHistory(true); return; }
  if (button.id === 'refresh-account') { await readFunds(); await readHistory(); return; }
  if (d.accountTab) { selectAccountTab(d.accountTab); return; }
  if (d.view) { setView(d.view); if (d.view === 'markets' && !state.catalogRead) loadMarkets(); }
  if (d.zoom) { state.depthRange = Math.max(.05, Math.min(25, state.depthRange * (d.zoom === 'in' ? .5 : 2))); $('#depth-range').value = String(state.depthRange); renderChart(); }
  if (d.chart) { state.chart = d.chart; document.querySelectorAll('[data-chart]').forEach(el => el.classList.toggle('active', el === button)); renderChart(); if (state.chart === 'price' && live()) readCandles(); }
  if (d.bookView) { state.bookView = d.bookView; document.querySelectorAll('[data-book-view]').forEach(el => el.classList.toggle('active', el === button)); renderTape(); if (state.bookView === 'trades' && live()) readTrades(); }
  if (d.open === 'create') showCreate();
  if ('close' in d) $('#modal').close();
  if (d.funds) await showFunds(d.funds, d.token);
  if (d.selectMarket) selectMarket(d.selectMarket);
  if (d.orderTab) { state.orderTab = d.orderTab; document.querySelectorAll('[data-order-tab]').forEach(el => el.classList.toggle('active', el === button)); if (live()) renderOrders(); }
  if (d.ticket) { state.ticket = d.ticket; document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el === button)); renderTicket(); }
  // A ticket's side or kind: the plugin lays it out again; what was typed stays.
  const ticket = button.closest('form');
  if (d.side && ticket?.id === 'lend-form') { state.lendBase = d.side === 'buy'; renderEarn(); }
  else if (d.side) { state.side = d.side; renderTicket(); }
  if (d.type) { state.type = d.type; renderTicket(); }
  // A part of what is available: the plugin resolves it and says the
  // amount, which is written in the field.
  if (d.percent && forms.has(ticket?.id)) {
    const got = await exchange.attempt('estimate', { draft: { ...formDraftOf(ticket), amount: `${d.percent}%` } });
    if (got.ok && !got.value.problem) { ticket.elements.amount.value = got.value.amount; refreshForm(ticket); } else toast(got.ok ? got.value.problem : got.error.message, 'error');
  }
  // A level of the book pointed at: the ticket the plugin lays out for it.
  if (d.ticks && button.classList.contains('book-row')) {
    state.ticket = 'spot';
    document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === 'spot'));
    await renderTicket({ level: { bid: d.bid === 'true', ticks: d.ticks }, keep: false });
  }
  if (['liquidate', 'process', 'renew'].includes(d.action)) await place(draft(d.action));
  if (d.rowAction) { const row = (d.list === 'positions' ? state.positions.rows : state.own[d.list])?.[Number(d.at)]; const action = row?.shown.actions[Number(d.actionAt)]; if (action) await rowAction(action); }
});
document.addEventListener('submit', async event => {
  event.preventDefault();
  const form = event.target; if (state.pending) return;
  const f = new FormData(form), m = live();
  try {
    if (form.id === 'market-search-form') { await selectMarket(String(f.get('market'))); return; }
    if (form.id === 'asset-search-form') { await findAsset(String(f.get('token'))); return; }
    if (form.id === 'funds-form') { await moveFundsNow(formDraftOf(form)); return; }
    if (forms.has(form.id)) {
      const d = formDraftOf(form), created = form.id === 'create-form', before = new Set(state.catalog.map(row => key(row.id)));
      const receipt = await place(d);
      // The new market is found where the chain lists it (its number is the chain's to give).
      if (receipt && created) { await loadMarkets(); const made = state.catalog.filter(row => !before.has(key(row.id)) && key(row.base.id) === typed(d.token_text) && key(row.quote.id) === typed(d.other_text)); if (made.length === 1) await selectMarket(made[0].id); else { setView('markets'); toast('Market created. Find it in the list of markets, or among your liquidity positions.'); } }
    }
  } catch (error) { toast(error.message, 'error'); }
});
document.addEventListener('input', event => { const form = event.target.closest('form'); if (forms.has(form?.id)) refreshForm(form); });
$('#candle-resolution').addEventListener('change', () => { state.interval = Number($('#candle-resolution').value); renderChart(); if (live()) readCandles(); });
$('#older-candles').addEventListener('click', () => { const cache = state.candles.get(`${state.market}:${state.interval}`); if (cache?.older) readCandles({ before: cache.older }); });
$('#latest-candles').addEventListener('click', () => { if (live()) readCandles(); });
function zoomCandles(step) { const at = CANDLE_ZOOMS.indexOf(state.candleCount) + step; if (at < 0 || at >= CANDLE_ZOOMS.length) return; state.candleCount = CANDLE_ZOOMS[at]; renderChart(); if (live()) readCandles(); }
$('#zoom-in-candles').addEventListener('click', () => zoomCandles(-1));
$('#zoom-out-candles').addEventListener('click', () => zoomCandles(1));
$('#depth-chart').addEventListener('wheel', event => { if (state.chart !== 'price' || !event.deltaY) return; event.preventDefault(); zoomCandles(event.deltaY > 0 ? 1 : -1); }, { passive: false });
$('#depth-range').addEventListener('input', () => { try { depthBounds(1, $('#depth-range').value); state.depthRange = Number($('#depth-range').value); renderChart(); } catch { /* Keep the prior view while a custom number is incomplete. */ } });
$('#depth-range').addEventListener('change', () => { try { depthBounds(1, $('#depth-range').value); state.depthRange = Number($('#depth-range').value); renderChart(); } catch (error) { toast(error.message, 'error'); $('#depth-range').value = String(state.depthRange); } });
// A resize is drawn again once it has settled (a drawing matter; nothing is asked).
let resizeTimer; window.addEventListener('resize', () => { clearTimeout(resizeTimer); resizeTimer = setTimeout(() => { if (live()) renderChart(); }, 100); });
// The user chose another appearance (or the device changed): the charts are drawn again in that scheme's colours,
// and the browser's own bar takes the page's ground.
const themeColor = () => document.querySelector('meta[name="theme-color"]')?.setAttribute('content', tone('bg'));
lib.preferences.subscribe(() => { themeColor(); previousChartSignature = ''; renderChart(); });
themeColor();
document.addEventListener('change', async event => {
  const el = event.target;
  if (el.id === 'funds-form-token') { state.fundsToken = el.value; await renderTicket(); readFunds([Number(el.value)]); return; }
  // The tokens of a new market were named: the plugin lays the ticket out
  // for them (their symbols by the reserves); what was typed stays.
  if (el.closest('#create-form') && ['token', 'other'].includes(el.name)) await openModal(formDraftOf($('#create-form')), { keep: true });
});
$('#market-select').addEventListener('change', () => selectMarket($('#market-select').value));
// The user asked: the open market, its book and what is theirs are read again.
async function refreshAll() {
  if (!state.market) { await loadMarkets(); return; }
  state.book.true.expanded = state.book.false.expanded = false; state.book.true.shown = state.book.false.shown = 14;
  const got = await exchange.attempt('refresh');
  if (!got.ok) { toast(got.error.message, 'error'); return; }
  state.m = got.value; render();
  await Promise.all([readBook(), readOwn(), readFunds()]);
  if (state.bookView === 'trades') readTrades();
  if (state.chart === 'price') readCandles();
}
$('#refresh').addEventListener('click', refreshAll);
$('#refresh-depth').addEventListener('click', refreshAll);
$('#continue-collect').addEventListener('click', () => { if (state.collect) collect(state.collect.next); });
$('#cancel-collect').addEventListener('click', () => { state.collect = null; renderCollect(); });
$('#more-markets').addEventListener('click', () => loadMarkets(true));
$('#more-positions').addEventListener('click', () => loadOwnPositions(true));
$('#refresh-positions').addEventListener('click', () => loadOwnPositions());
for (const id of ['position-kind', 'position-market']) $('#' + id).addEventListener('change', () => loadOwnPositions());
$('#refresh-assets').addEventListener('click', () => { walletBalances.clear(); readFunds(); renderBalances(); });
for (const bid of [false, true]) $(bid ? '#more-bids' : '#more-asks').addEventListener('click', () => { const held = state.book[bid]; held.expanded = true; held.shown += 100; if (held.rows.length < held.shown && held.more) readBook(); else renderBook(); });
$('#modal').addEventListener('click', event => { if (event.target === $('#modal')) { const r = $('#modal').getBoundingClientRect(); if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) $('#modal').close(); } });
document.addEventListener('keydown', event => { if (event.key === 'Enter' && event.target.classList.contains('book-row')) event.target.click(); });
initialize();
