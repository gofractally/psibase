// The exchange's page: a VIEW of the exchange's client plugin
// (`/client-plugin.wasm`, through `clientPlugin()` of common-lib).
//
// It draws what the plugin answers and tells it what the user did. It holds
// no credential, makes no request of its own (no fetch, no GraphQL, no REST,
// no legacy supervisor) and no timer asks for anything: what is shown
// changes when the plugin says so (`market_changed`, `book_changed`,
// `executed`, `positions_changed`, `funds_changed`).
//
// Every figure of a transaction is the plugin's: a ticket is a `Draft` of
// what was typed, `estimate(draft)` says what it would do (or why not) and
// `place(draft)` sends it. A command's reply is a receipt ("applied in block
// N"); nothing on the screen is changed from a reply.
//
// What this file computes: the two SVG charts' geometry, the book's depth
// bars and change flashes, and the defaults a ticket opens with.
import * as lib from '/common/common-lib.js';
import { decimal, timesStep, typed, u64, safeText as esc } from './amounts.js';
import { bars, candleTimeLabel, chartWindow, depthBounds, CANDLE_INTERVALS, CANDLE_ZOOMS } from './charts.js';
import { account, accountRoute, accountText, initialMarket, livenessLine, marketUrl, moveFunds, thisApp, viewUrl, walletAccount, walletPage } from './links.js';

const exchange = lib.clientPlugin();
const $ = selector => document.querySelector(selector);
const first = (n, after = null) => ({ first: n, after, last: null, before: null });
const last = (n, before = null) => ({ first: null, after: null, last: n, before });
const side = () => ({ rows: [], more: false, shown: 14, expanded: false });
const ownLists = () => ({ orders: [], stops: [], loans: [], lending: [], liquidity: [], more: {} });
const state = {
  user: null, accounts: [], market: null, m: null, catalog: [], catalogMore: null, catalogRead: false,
  side: 'buy', type: 'market', ticket: 'spot', orderTab: 'orders', pending: false, activity: [],
  chart: 'price', interval: 5, depthRange: 2, candleCount: 60, bookView: 'orders',
  book: { true: side(), false: side() }, trades: [], tradesFor: null, candles: new Map(),
  own: ownLists(), funds: new Map(), reserved: new Map(), tokens: new Map(), extraAssets: new Set(),
  fundsToken: null, accountTab: 'assets', collect: null, positions: { rows: [], more: null, read: false, loading: false, scope: '' },
  epoch: 0, hostState: null, view: 'trade',
  history: { rows: [], more: null, read: false, loading: false, scope: null }, liveness: null, heardAt: 0,
};
let toastTimer, previousDepth = new Map(), previousChartSignature = '', previousTapeSignature = '';
const key = v => String(v ?? '');
const live = () => state.m && key(state.m.id) === key(state.market) ? state.m : null;
const coin = t => `<span class="coin ${t.symbol === 'BTC' ? 'coin-btc' : t.symbol === 'USD' ? 'coin-usd' : 'coin-other'}">${t.symbol === 'BTC' ? '₿' : t.symbol === 'USD' ? '$' : esc(t.symbol.replace('#', '').slice(0, 1))}</span>`;
const empty = (heading, message, icon = '≋') => `<div class="empty-state"><span class="empty-icon">${icon}</span><strong>${esc(heading)}</strong><span>${esc(message)}</span></div>`;
const estimateLine = (label, text) => `<div class="estimate-line"><span>${esc(label)}</span><strong>${esc(text)}</strong></div>`;
// Every draft the plugin is asked about or sent is made here: its four texts
// are what was typed (amounts.js `typed`), never a figure the page made of it.
const draft = (kind, fields = {}) => { const d = { kind, market: u64(state.market || 0), side: false, price: '', ticks: 0, amount: '', second: '', owned: 0, token: 0, other: 0, lot: '', ...fields }; for (const text of ['price', 'amount', 'second', 'lot']) d[text] = typed(d[text]); return d; };
const rememberTokens = m => { for (const t of [m.base, m.quote]) state.tokens.set(key(t.id), t); };
const knownTokens = () => [...state.tokens.values()].sort((a, b) => a.id - b.id);
const token = id => state.tokens.get(key(id)) || { id: Number(id), symbol: `#${id}`, precision: 0 };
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

// ---- who is signed in: the supervisor's frame says; signing in, switching,
// connecting and logging out are VISITS to the sign-in page (`signInUrls`).
async function readSession() {
  const answer = await exchange.session();
  if (answer.unavailable) {
    // The frame cannot say (always so on WebKit): who the host runs as.
    const user = exchange.state().user || null;
    state.user = user; state.accounts = user ? [user] : [];
  } else { state.user = answer.user; state.accounts = answer.accounts; }
  renderAccount();
}
function leaveFor(url) { rememberDraft(); location.href = url; }
function signIn() { leaveFor(lib.signInUrls.connect()); }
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
async function run(label, command) {
  if (state.pending) return null;
  if (!state.user) { toast('Sign in to continue.', 'error'); return null; }
  setPending(true);
  toast(`${label} · sending…`, 'pending');
  try {
    const receipt = await command();
    const block = Number(receipt?.block || 0);
    state.activity.unshift({ label, time: new Date().toISOString(), id: key(receipt?.id), block, account: state.user });
    state.activity = state.activity.slice(0, 100);
    try { localStorage.setItem('relay-recent-actions', JSON.stringify(state.activity)); } catch {}
    toast(`${label} · ${block ? `applied in block ${block}` : 'applied (the host did not say in which block)'}`);
    if ($('#modal').open) $('#modal').close();
    renderRecentActions();
    return receipt || {};
  } catch (error) { toast(error.message || String(error), 'error'); return null; }
  finally { setPending(false); }
}
const place = (label, d) => run(label, () => exchange.call('place', { draft: d }));
const act = (label, method, args) => run(label, () => exchange.call(method, args));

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
// is not public, so a visitor is sent to sign in (once; then it is said).
function refused(error) {
  if (state.user) { toast(error.message, 'error'); return; }
  $('#connection-banner').innerHTML = 'Sign in to use the exchange: its markets are shown to signed-in accounts. <button class="button small subtle" data-connect>Sign in</button>';
  $('#connection-banner').hidden = false;
  if (!sessionStorage.getItem('relay-sent-to-sign-in')) { try { sessionStorage.setItem('relay-sent-to-sign-in', '1'); } catch {} signIn(); }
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
    $('#depth-chart').innerHTML = '<div class="chart-empty">Supply liquidity to create the first market.</div>';
    $('#orders-content').innerHTML = empty('Your next market starts here', 'Create a market with two native tokens and initial liquidity.');
    if (!$('#ticket-content').innerHTML) $('#ticket-content').innerHTML = empty('No active market', 'Create and fund a market to start trading.');
    return;
  }
  const b = m.base, q = m.quote;
  for (const selector of ['#ticker-price', '#book-mid-price', '#chart-price']) $(selector).textContent = m.price;
  $('.pair-select>.coin').outerHTML = coin(b);
  document.querySelectorAll('.base-symbol').forEach(el => { el.textContent = b.symbol; });
  document.querySelectorAll('.quote-symbol').forEach(el => { el.textContent = q.symbol; });
  $('#reserve-base-label').textContent = `${b.symbol} liquidity`;
  $('#reserve-quote-label').textContent = `${q.symbol} liquidity`;
  $('#ticker-base').textContent = `${m.base_liquidity} ${b.symbol}`;
  $('#ticker-quote').textContent = `${m.quote_liquidity} ${q.symbol}`;
  $('#ticker-levels').textContent = m.spread ? `${m.spread} ${q.symbol}` : '—';
  $('#book-spread').textContent = m.spread ? `${m.spread} ${q.symbol} · ${m.spread_percent}%` : '—';
  $('#pair-subtitle').textContent = `Min ${m.min_size} ${b.symbol} · price step ${m.price_step} ${q.symbol}`;
  $('#pair-subtitle').title = `Market #${m.id}: minimum order size ${m.min_size} ${b.symbol}, price increment ${m.price_step} ${q.symbol}. As of block ${m.block}.`;
  $('#market-mode').textContent = m.mode;
  $('#market-mode').className = `market-mode ${m.funding_paused ? 'paused' : m.margin_enabled ? 'enabled' : 'spot-only'}`;
  $('#market-mode').title = m.funding_paused ? 'New funding is paused for this market.' : m.margin_enabled ? 'This book was funded with tokens eligible for protected margin lending.' : 'This book supports spot trading.';
  const credit = String(m.margin_enabled && !m.funding_paused);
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
function renderMarketList() {
  $('#market-list').innerHTML = catalogMarkets().map(m => `<tr><td><div class="asset-name">${coin(m.base)}<div><strong>${esc(m.base.symbol)} / ${esc(m.quote.symbol)} · #${esc(m.id)} <span class="market-mode ${m.margin_enabled && !m.funding_paused ? 'enabled' : 'spot-only'}">${esc(m.mode)}</span></strong><small>Min ${esc(m.min_size)} ${esc(m.base.symbol)} · price step ${esc(m.price_step)} ${esc(m.quote.symbol)}</small></div></div></td><td>${esc(m.price)}</td><td>${esc(m.base_liquidity)} ${esc(m.base.symbol)}</td><td>${esc(m.quote_liquidity)} ${esc(m.quote.symbol)}</td><td>${m.spread ? esc(m.spread) : '—'}</td><td><button class="button small subtle" data-select-market="${esc(m.id)}">Trade →</button></td></tr>`).join('')
    || `<tr><td colspan="6" style="text-align:center;padding:35px;color:var(--muted)">${state.catalogRead ? 'Supply liquidity to create the first market.' : 'Reading the markets…'}</td></tr>`;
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
      return `<div class="book-row ${change}" style="--depth:${depth}%" data-price="${esc(l.price)}" data-ticks="${esc(l.price_ticks)}" tabindex="0" role="button" aria-label="Set limit price ${esc(l.price)}" title="Cumulative depth: ${esc(l.total_base_text)} ${esc(m.base.symbol)}"><span>${esc(l.price)}</span><span>${esc(l.size_text)}</span><span>${esc(l.total_quote_text)}</span></div>`;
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
  $('#recent-trades').innerHTML = `<div class="trade-columns"><span>Price ${esc(m.quote.symbol)}</span><span>Size ${esc(m.base.symbol)}</span><span>Time (UTC)</span></div>${trades.map(t => `<div class="trade-print" title="${esc(t.kind)}"><span class="${t.sell ? 'side-sell' : 'side-buy'}">${esc(t.price)}</span><span>${esc(t.size)}</span><time>${esc(t.time || `#${t.id}`)}</time></div>`).join('')}${trades.length ? '' : empty('No trades yet', 'Completed trades will appear here.', '↗')}`;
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
// SVG geometry only: no plotted Number is ever used for a transaction.
function renderDepthChart(m, levels) {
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
  const grid = [.25, .5, .75, 1].map(v => `<line x1="${left}" x2="${right}" y1="${py(v)}" y2="${py(v)}" stroke="#223044" stroke-dasharray="2 5"/><text x="${left - 8}" y="${py(v) + 3}" fill="#627994" font-size="9" text-anchor="end">${(max * v / 10 ** b.precision).toLocaleString(undefined, { maximumFractionDigits: axisDecimals })}</text>`).join('');
  const labels = [low, (low + mid) / 2, mid, (mid + high) / 2, high].map((p, i) => `<text x="${px(p)}" y="${H - 7}" fill="#7187a1" font-size="9" text-anchor="${i === 0 ? 'start' : i === 4 ? 'end' : 'middle'}">${p.toLocaleString(undefined, { maximumFractionDigits: 0 })}</text>`).join('');
  $('#depth-chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Current buy and sell market depth"><defs><linearGradient id="bidFill" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#33d4a3" stop-opacity=".21"/><stop offset="1" stop-color="#33d4a3" stop-opacity=".015"/></linearGradient><linearGradient id="askFill" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#f47888" stop-opacity=".19"/><stop offset="1" stop-color="#f47888" stop-opacity=".015"/></linearGradient></defs>${grid}<path d="${bidPath} L${px(low)},${bottom} L${px(mid)},${bottom} Z" fill="url(#bidFill)"/><path d="${askPath} L${px(high)},${bottom} L${px(mid)},${bottom} Z" fill="url(#askFill)"/><path d="${bidPath}" stroke="#33d4a3" fill="none" stroke-width="2"/><path d="${askPath}" stroke="#f47888" fill="none" stroke-width="2"/><line x1="${px(mid)}" x2="${px(mid)}" y1="${top}" y2="${bottom}" stroke="#4e6685" stroke-dasharray="3 5"/><line x1="${left}" x2="${right}" y1="${bottom}" y2="${bottom}" stroke="#2d3d52"/>${labels}<text x="${left}" y="8" fill="#627994" font-size="8">${esc(b.symbol)}</text></svg>`;
}
function renderPriceChart(m, cache) {
  const b = m.base, page = cache?.candles || [], places = m.price_precision;
  // A fixed number of candles, the latest of the page, one slot each.
  const shown = chartWindow(page, state.candleCount, state.interval), candles = shown.map(s => s.candle);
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
  const gaps = shown.filter(s => s.gap).map(s => { const x = left + s.slot * slotWidth; return `<line x1="${x}" x2="${x}" y1="${top}" y2="${volumeBottom}" stroke="#3a4a60" stroke-dasharray="1 4"><title>No trades before ${esc(candleTimeLabel(s.candle.time, state.interval))}</title></line>`; }).join('');
  const axisPrice = p => p > 0 && p < .000001 ? p.toExponential(3) : p.toLocaleString(undefined, { maximumFractionDigits: Math.min(18, Math.max(2, -Math.floor(Math.log10(hi)) + 3)) });
  const lines = [0, .25, .5, .75, 1].map(f => { const p = low + (high - low) * f, y = py(p); return `<line x1="${left}" x2="${right}" y1="${y}" y2="${y}" stroke="#223044" stroke-dasharray="2 5"/><text x="${left - 8}" y="${y + 3}" text-anchor="end" font-size="9" fill="#7187a1">${axisPrice(p)}</text>`; }).join('');
  const text = v => decimal(v, places);
  const bodies = candles.map(c => { const x = px(c.time), o = Number(c.open) / scale, h = Number(c.high) / scale, l = Number(c.low) / scale, close = Number(c.close) / scale, color = c.close >= c.open ? '#33d4a3' : '#f47888', y = Math.min(py(o), py(close)), height = Math.max(1.5, Math.abs(py(o) - py(close))); return `<g><title>${esc(c.label)} UTC · O ${esc(text(c.open))} H ${esc(text(c.high))} L ${esc(text(c.low))} C ${esc(text(c.close))}</title><line x1="${x}" x2="${x}" y1="${py(h)}" y2="${py(l)}" stroke="${color}" stroke-width="1.2"/><rect x="${x - width / 2}" y="${y}" width="${width}" height="${height}" rx=".6" fill="${color}" opacity="${c.complete ? 1 : .7}"/></g>`; }).join('');
  const labelTimes = [...new Set([candles[0].time, candles[Math.floor(candles.length / 2)].time, candles.at(-1).time])];
  const labels = labelTimes.map((time, index) => `<text x="${px(time)}" y="${H - 9}" fill="#7187a1" font-size="9" text-anchor="${labelTimes.length === 1 ? 'middle' : index === 0 ? 'start' : index === labelTimes.length - 1 ? 'end' : 'middle'}">${esc(candleTimeLabel(time, state.interval))}</text>`).join('');
  const close = Number(candles.at(-1).close) / scale;
  const maxVolume = candles.reduce((maximum, c) => c.volume > maximum ? c.volume : maximum, 1n);
  const volumeBars = candles.map(c => { const height = Number(c.volume) / Number(maxVolume) * (volumeBottom - volumeTop), color = c.close >= c.open ? '#33d4a3' : '#f47888'; return `<rect x="${px(c.time) - width / 2}" y="${volumeBottom - height}" width="${width}" height="${Math.max(1, height)}" fill="${color}" opacity=".33"><title>${esc(c.volumeText)} ${esc(b.symbol)}</title></rect>`; }).join('');
  const volumeAxis = `<line x1="${left}" x2="${right}" y1="${volumeTop}" y2="${volumeTop}" stroke="#223044"/><text x="${left - 8}" y="${volumeTop + 8}" text-anchor="end" font-size="8" fill="#7187a1">${esc(decimal(maxVolume, b.precision, 6))}</text><text x="${left + 5}" y="${volumeTop + 10}" font-size="8" fill="#7187a1">Volume ${esc(b.symbol)}</text>`;
  $('#depth-chart').innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${state.interval === 86400 ? 'Daily' : state.interval === 3600 ? 'Hourly' : state.interval + '-second'} trading candlesticks">${lines}<line x1="${left}" x2="${right}" y1="${py(close)}" y2="${py(close)}" stroke="#7187a1" stroke-dasharray="3 5" opacity=".5"/>${gaps}${bodies}${volumeAxis}${volumeBars}${labels}</svg>`;
}

// ---- the ticket
const connectPrompt = (heading, text) => `<div class="ticket-body"><div class="wallet-empty"><span>◎</span><h3>${esc(heading)}</h3><p>${esc(text)}</p><button class="button primary" data-connect>Sign in</button></div></div>`;
function renderTicket() {
  $('#ticket-content').dataset.ready = '1';
  if (['deposit', 'withdraw'].includes(state.ticket)) { renderFunds(); return; }
  const m = live(); if (!m) return;
  $('#ticket-heading').textContent = 'Place an order';
  if (!state.user) { $('#ticket-content').innerHTML = connectPrompt('Trade with your account', 'Sign in with your Psibase account to place orders. Your tokens stay under your account’s authority.'); return; }
  const b = m.base, q = m.quote, sell = state.side === 'sell', input = state.type === 'limit' ? b : (sell ? b : q);
  const credit = m.margin_enabled && !m.funding_paused;
  $('#ticket-content').dataset.credit = String(credit);
  const ticks = BigInt(m.price_ticks), stepped = (numerator) => timesStep(ticks * numerator / 100n, m.price_step);
  if (state.ticket === 'margin' && !credit) {
    $('#ticket-content').innerHTML = `<div class="ticket-body"><div class="credit-unavailable"><span>◇</span><h3>${esc(m.mode)}</h3><p id="credit-reason"></p><button type="button" class="button subtle" data-view="markets">Browse markets</button></div><p class="help-inline">You can still manage existing orders and repay existing positions below.</p></div>`;
    // Why not, in the plugin's words.
    exchange.attempt('estimate', { draft: draft('borrow', { side: true, price: '1', amount: '1' }) }).then(got => { if ($('#credit-reason')) $('#credit-reason').textContent = got.ok ? got.value.problem : got.error.message; });
    return;
  }
  if (state.ticket === 'margin') {
    $('#ticket-content').innerHTML = `<form id="margin-form" class="ticket-body"><div class="buy-sell-toggle"><button type="button" class="${!sell ? 'active' : ''}" data-side="buy">Long ${esc(b.symbol)}</button><button type="button" class="${sell ? 'active' : ''}" data-side="sell">Short ${esc(b.symbol)}</button></div><div class="available-row"><span>Collateral available</span><strong id="ticket-available">—</strong></div><label>Liquidation trigger price<div class="input-wrap"><input name="price" inputmode="decimal" placeholder="0.00" required><span>${esc(q.symbol)}</span></div></label><label>Collateral amount<div class="input-wrap"><input name="collateral" inputmode="decimal" required><span>${esc(sell ? q.symbol : b.symbol)}</span></div></label><div id="order-estimate" class="estimate-box"></div><button type="submit" class="button ${sell ? 'sell' : 'buy'}">Borrow ${esc(sell ? b.symbol : q.symbol)}</button><p class="help-inline">Collateral remains reserved until repayment or liquidation. The financing charge is included in the amount owed.</p><button class="button ghost" type="button" data-action="liquidate" style="margin-top:15px">Process liquidations</button><button class="button ghost" type="button" data-action="process" title="Execute stop orders whose trigger was reached" style="margin-top:8px">Process stop orders</button><button class="button ghost" type="button" data-action="renew" title="Start a new 30-day lending term after all debt is closed" style="margin-top:8px">Renew lending term</button></form>`;
    // Defaults a person can change: 80% / 120% of the relay's price, and the
    // collateral of ONE unit of the loan (two lots, or their value there).
    const suggested = ticks * (sell ? 120n : 80n) / 100n;
    $('#margin-form input[name=price]').value = timesStep(suggested, m.price_step);
    $('#margin-form input[name=collateral]').value = sell ? decimal(2n * suggested * BigInt(m.quote_tick), q.precision, q.precision, false) : decimal(2n * BigInt(m.base_lot), b.precision, b.precision, false);
  } else {
    const isLimit = state.type === 'limit', isStop = state.type === 'stop';
    const description = isStop ? 'Your order is funded now and executes at market when the trigger is reached. The execution price may differ from the trigger. What it bought and what it did not spend are held for you by the exchange, to claim.' : isLimit ? 'A limit order executes at your price or better. You can cancel its remaining amount at any time.' : 'Your order executes against available buy and sell liquidity. Your minimum receive amount is protected.';
    const placeholder = input.precision ? `0.${'0'.repeat(input.precision)}` : '0';
    $('#ticket-content').innerHTML = `<form id="spot-form" class="ticket-body">
      <div class="buy-sell-toggle"><button type="button" class="${!sell ? 'active' : ''}" data-side="buy">Buy</button><button type="button" class="${sell ? 'active' : ''}" data-side="sell">Sell</button></div>
      <div class="order-type">${[['market', 'Market'], ['limit', 'Limit'], ['stop', 'Stop market']].map(([type, label]) => `<button type="button" data-type="${type}" class="${state.type === type ? 'active' : ''}">${label}</button>`).join('')}</div>
      <div class="available-row"><span>Available to trade</span><strong id="ticket-available">—</strong></div>
      ${isLimit || isStop ? `<label>${isStop ? 'Trigger price' : 'Limit price'}<div class="input-wrap"><input name="price" inputmode="decimal" placeholder="0.00" required><span>${esc(q.symbol)}</span></div></label>` : ''}
      <label>${isLimit || (isStop && sell) ? 'Size' : sell ? 'Amount to sell' : 'Amount to spend'}<div class="input-wrap"><input name="amount" inputmode="decimal" placeholder="${placeholder}" required><span>${esc(input.symbol)}</span></div></label>
      <div class="percentage-row">${[25, 50, 75, 100].map(n => `<button type="button" data-percent="${n}">${n}%</button>`).join('')}</div>
      ${state.type === 'market' ? '<label>Slippage limit<div class="input-wrap"><input name="slippage" inputmode="decimal" value="1.00" required><span>%</span></div></label>' : ''}
      <div id="order-estimate" class="estimate-box"></div>
      <button type="submit" class="button ${sell ? 'sell' : 'buy'}">${isStop ? `Place ${sell ? 'sell' : 'buy'} stop` : `${sell ? 'Sell' : 'Buy'} ${esc(b.symbol)}`}</button><p class="help-inline">${description}</p></form>`;
    // A default a person can change: 5% from the relay's price, on the side
    // a resting order (or a stop not yet reached) would be.
    if (isLimit || isStop) $('#spot-form input[name=price]').value = stepped(isStop ? (sell ? 95n : 105n) : (sell ? 105n : 95n));
  }
  updateEstimates();
}
// What the ticket on screen asks for, as the plugin takes it.
function ticketDraft(amount = null) {
  const sell = state.side === 'sell';
  if ($('#margin-form')) { const f = $('#margin-form').elements; return draft('borrow', { side: !sell, price: f.price.value.trim(), amount: amount ?? f.collateral.value.trim() }); }
  if ($('#spot-form')) { const f = $('#spot-form').elements; return draft(state.type, { side: !sell, price: f.price?.value.trim() || '', amount: amount ?? f.amount.value.trim(), second: f.slippage?.value.trim() || '' }); }
  return null;
}
// An estimate into its box: the plugin's lines, or its words for why not.
function showEstimate(area, got, { submit = null, available = null, quiet = false } = {}) {
  const problem = got.ok ? got.value.problem : got.error.message;
  if (area) area.innerHTML = problem ? (quiet ? '' : `<span class="subtext">${esc(problem)}</span>`) : got.value.lines.map(l => estimateLine(l.label, l.text)).join('');
  if (available) available.textContent = got.ok && got.value.available ? got.value.available : '—';
  if (submit) { if (got.ok && got.value.action && submit.dataset.keepLabel !== 'true') submit.textContent = got.value.action; submit.dataset.locked = String(Boolean(problem)); submit.disabled = state.pending || !state.user || Boolean(problem); }
  return !problem;
}
let estimateRound = 0;
async function updateEstimates() {
  updateLiquidityPreview();
  const d = ticketDraft(); if (!d || !live()) return;
  const round = ++estimateRound, form = $('#ticket-content form');
  const empty = !d.amount;
  const got = await exchange.attempt('estimate', { draft: d });
  if (round !== estimateRound || form !== $('#ticket-content form')) return;
  showEstimate($('#order-estimate'), got, { submit: form.querySelector('button[type=submit]'), available: $('#ticket-available'), quiet: empty });
  const m = live(), renew = $('[data-action=renew]');
  if (renew && m) { renew.dataset.locked = String(BigInt(m.debt_base) > 0n || BigInt(m.debt_quote) > 0n); renew.disabled = state.pending || renew.dataset.locked === 'true'; }
}
let liquidityRound = 0;
async function updateLiquidityPreview() {
  if (!live()) return;
  const round = ++liquidityRound, amount = $('#liquidity-form input[name=amount]').value.trim();
  const got = await exchange.attempt('estimate', { draft: draft('add_liquidity', { amount }) });
  if (round !== liquidityRound) return;
  showEstimate($('#liquidity-preview'), got, { quiet: !amount });
}
// Deposit and withdraw: the estimate is the plugin's; the transfer is made
// in the wallet (see links.js).
function renderFunds() {
  const deposit = state.ticket === 'deposit', tokens = knownTokens();
  if (!tokens.some(t => key(t.id) === key(state.fundsToken))) state.fundsToken = key(live()?.quote.id ?? tokens[0]?.id ?? '');
  const t = token(state.fundsToken);
  $('#ticket-heading').textContent = deposit ? 'Deposit funds' : 'Withdraw funds';
  if (!state.user) { $('#ticket-content').innerHTML = connectPrompt('Your tokens. Your account.', `Sign in with your Psibase account to ${deposit ? 'deposit into' : 'withdraw from'} the exchange.`); return; }
  $('#ticket-content').innerHTML = `<form id="funds-form" class="ticket-body" data-mode="${deposit ? 'deposit' : 'withdraw'}"><p class="funds-intro">${deposit ? 'Move tokens from your wallet into your trading balance: what the exchange holds for you.' : 'Take tokens of your trading balance back to your wallet.'}</p><label>Token<select name="token" id="funds-token">${tokens.map(t => `<option value="${esc(t.id)}" ${key(t.id) === key(state.fundsToken) ? 'selected' : ''}>${esc(t.symbol)}</option>`).join('')}</select></label><div class="available-row"><span>${deposit ? 'Wallet balance' : 'Trading balance'}</span><strong id="funds-available">—</strong></div><label>Amount<div class="input-wrap"><input name="amount" inputmode="decimal" placeholder="0.00" required><span>${esc(t.symbol)}</span></div></label>${deposit ? '' : `<div class="percentage-row">${[25, 50, 75, 100].map(n => `<button type="button" data-funds-percent="${n}">${n}%</button>`).join('')}</div>`}<div id="funds-estimate" class="estimate-box"></div><a id="funds-link" class="button primary">${deposit ? 'Deposit in your wallet ↗' : 'Withdraw in your wallet ↗'}</a><p class="help-inline" id="funds-how">${deposit ? 'Deposits are made in your wallet, not on this page: a browser cannot yet ask you about one transaction of two apps. The link takes you to your wallet’s deposit page with the token and amount filled in, to confirm there, and the wallet leads you back here. Tokens that were sent to you and still wait to be accepted are not in your wallet balance yet: the wallet’s page says so and where to accept them. Where the exchange has not taken this token before, it is first asked to (one transaction of the exchange’s own).' : 'Withdrawals are made in your wallet, not on this page: the link takes you to your wallet’s withdraw page with the token and amount filled in, to confirm there, and the wallet leads you back here. Funds committed to open orders or collateral are released by cancelling the order or repaying the loan.'}</p></form>`;
  updateFundsTicket();
}
let fundsRound = 0;
async function updateFundsTicket() {
  const form = $('#funds-form'); if (!form) return;
  const deposit = form.dataset.mode === 'deposit', id = Number(state.fundsToken), round = ++fundsRound, amount = form.elements.amount.value.trim();
  const got = await exchange.attempt('estimate', { draft: draft(deposit ? 'deposit' : 'withdraw', { market: 0, token: id, amount }) });
  if (round !== fundsRound || form !== $('#funds-form')) return;
  const fine = showEstimate($('#funds-estimate'), got, { quiet: !amount });
  const link = $('#funds-link');
  link.href = moveFunds(deposit ? 'deposit' : 'withdraw', id, fine ? got.value.amount : '', comeBack()).url; link.classList.toggle('subtle', !fine);
  if (deposit) { const known = walletBalances.has(key(id)) ? walletBalances.get(key(id)) : await walletBalance(id); if (round === fundsRound && $('#funds-available')) $('#funds-available').innerHTML = known ? esc(known) : `<a href="${esc(walletPage('/token/' + id))}" target="_blank" rel="noopener">in your wallet ↗</a>`; }
  else $('#funds-available').textContent = state.funds.get(key(id))?.held_text ?? (got.ok && got.value.available ? got.value.available : '—');
}

// Where the wallet brings the user back to: this page, at the open market.
const comeBack = () => { const url = new URL(location.origin + location.pathname); if (state.market) url.searchParams.set('market', state.market); return url.href; };
// Leaving for the wallet. For a deposit the exchange must have offered the
// token (the wallet's page refuses otherwise): asked of the plugin, and made
// first where it has not (the exchange's own action; anybody may ask it).
async function goMoveFunds() {
  const form = $('#funds-form'); if (!form || state.pending) return;
  const deposit = form.dataset.mode === 'deposit', id = Number(state.fundsToken), amount = form.elements.amount.value.trim();
  const got = amount ? await exchange.attempt('estimate', { draft: draft(deposit ? 'deposit' : 'withdraw', { market: 0, token: id, amount }) }) : null;
  if (got && (!got.ok || got.value.problem)) { toast(got.ok ? got.value.problem : got.error.message, 'error'); return; }
  const move = moveFunds(deposit ? 'deposit' : 'withdraw', id, got ? got.value.amount : '', comeBack());
  if (move.needsOffer) {
    const offered = await exchange.attempt('offered', { token: id });
    if (!offered.ok) { toast(offered.error.message, 'error'); return; }
    if (!offered.value && !await act(`Have the exchange take ${token(id).symbol}`, 'offer', { token: id })) return;
  }
  leaveFor(move.url);
}

// ---- the user's orders and positions of the open market
function renderOrders() {
  const m = live(); if (!m) return;
  const b = m.base;
  if (!state.user) { $('#orders-content').innerHTML = empty('Your orders will appear here', 'Sign in to see your orders and positions.'); $('#order-count').textContent = '0'; $('#loan-count').textContent = '0'; return; }
  const { orders, stops, loans, more } = state.own, armed = stops.filter(s => s.status === 'armed');
  $('#order-count').textContent = String(orders.length + armed.length) + (more.orders || more.stops ? '+' : '');
  $('#loan-count').textContent = String(loans.length) + (more.loans ? '+' : '');
  let html;
  if (state.orderTab === 'loans') {
    html = loans.length ? `<table class="data-table"><thead><tr><th>Position</th><th>Liquidation price</th><th>Amount owed</th><th>Collateral</th><th></th></tr></thead><tbody>${loans.map((p, at) => `<tr><td><span class="${p.long ? 'side-buy' : 'side-sell'}">${p.long ? 'Long' : 'Short'} ${esc(b.symbol)}</span></td><td>${esc(p.price)}</td><td>${p.active ? esc(p.owed) : `—<br><small>${esc(p.surplus)} to claim</small>`}</td><td>${p.active ? esc(p.collateral) : 'Released'}</td><td><button class="button small ${p.active ? 'subtle' : 'primary'}" data-row-action="${p.active ? 'repay' : 'claim'}" data-list="loans" data-at="${at}">${p.active ? 'Repay' : 'Close'}</button></td></tr>`).join('')}</tbody></table>` : empty('No margin positions', 'Open a position from the Margin tab.', '◇');
  } else {
    html = orders.length || stops.length ? `<table class="data-table"><thead><tr><th>Order</th><th>Price / trigger</th><th>Remaining</th><th>Status</th><th></th></tr></thead><tbody>${orders.map((p, at) => `<tr><td><span class="${p.bid ? 'side-buy' : 'side-sell'}">${p.bid ? 'Buy' : 'Sell'} ${esc(b.symbol)}</span><small class="order-kind">Limit</small></td><td>${esc(p.price)}</td><td>${esc(p.remaining || '—')}${p.proceeds ? `<small class="order-kind">earned ${esc(p.proceeds)}</small>` : ''}</td><td><span class="order-status">${p.status === 'open' ? 'Open' : p.status === 'filled' ? 'Filled' : 'Remainder'}</span></td><td>${p.status === 'filled' ? '' : `<button class="button small subtle" data-row-action="cancel" data-list="orders" data-at="${at}">Cancel</button>`}<button class="button small ${p.status === 'filled' ? 'primary' : 'ghost'}" data-row-action="settle" data-list="orders" data-at="${at}">Receive proceeds</button></td></tr>`).join('')}${stops.map((p, at) => {
      const done = p.status !== 'armed', paid = [p.received && `${p.received} received`, p.returned && `${p.returned} returned`].filter(Boolean).join(' · ');
      return `<tr><td><span class="${p.sell ? 'side-sell' : 'side-buy'}">${p.sell ? 'Sell' : 'Buy'} ${esc(b.symbol)}</span><small class="order-kind">Stop market</small></td><td>${esc(p.trigger)}<small class="order-kind">${p.sell ? 'At or below' : 'At or above'}</small></td><td>${done ? esc(paid || '—') : esc(p.remaining)}</td><td><span class="order-status">${esc(p.status.replace('_', ' '))}</span></td><td><button class="button small ${done ? 'primary' : 'subtle'}" data-row-action="${done ? 'claimstop' : 'cancelstop'}" data-list="stops" data-at="${at}">${done ? 'Return to balance' : 'Cancel'}</button></td></tr>`;
    }).join('')}</tbody></table>` : empty('Your orders will appear here', 'Place a limit or stop order at your chosen price.', '≋');
  }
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
    const block = Number(done.receipt?.block || 0);
    state.collect = done.next ? { next: done.next, user: state.user } : null;
    if (done.receipt) { state.activity.unshift({ label: `Collect proceeds (${done.claimed})`, time: new Date().toISOString(), id: key(done.receipt.id), block, account: state.user }); try { localStorage.setItem('relay-recent-actions', JSON.stringify(state.activity.slice(0, 100))); } catch {} renderRecentActions(); }
    toast(`Looked at ${done.looked_at} of your positions: ${done.claimed ? `${done.claimed} claimed${block ? `, applied in block ${block}` : ''}` : 'nothing to claim there'}${done.next ? '. There are more to look at.' : '.'}`);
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
  const b = m.base, q = m.quote, credit = m.margin_enabled && !m.funding_paused;
  const lendSubmit = $('#lend-form button[type=submit]');
  lendSubmit.dataset.locked = String(!credit); lendSubmit.disabled = state.pending || !state.user || !credit;
  $('#lend-eligibility').textContent = m.funding_paused ? 'New funding is paused for this market. What is open can still be closed.' : 'This book supports spot trading. Choose a margin-enabled market to borrow or supply a lending vault.';
  $('#lend-eligibility').hidden = credit;
  const liquiditySubmit = $('#liquidity-form button[type=submit]');
  liquiditySubmit.dataset.locked = String(m.funding_paused); liquiditySubmit.disabled = state.pending || !state.user || m.funding_paused;
  $('#vault-stats').innerHTML = `<div class="vault-summary">${[m.vault_base_text, m.vault_quote_text].map((text, i) => `<div class="stat-cell"><small>${esc(i ? q.symbol : b.symbol)} cash available</small><strong>${esc(text)}</strong>${m.maturity_text ? `<small class="unit">term ends ${esc(m.maturity_text)}</small>` : ''}</div>`).join('')}</div>`;
  $('#lend-asset').options[0].textContent = q.symbol; $('#lend-asset').options[1].textContent = b.symbol;
  $('#lend-token').textContent = $('#lend-asset').value === 'true' ? b.symbol : q.symbol;
  $('#liquidity-token').textContent = b.symbol;
  $('#relay-stats').innerHTML = `<div class="relay-summary"><div class="stat-cell"><small>${esc(b.symbol)} reserve</small><strong>${esc(m.base_liquidity)}</strong></div><div class="stat-cell"><small>${esc(q.symbol)} reserve</small><strong>${esc(m.quote_liquidity)}</strong></div></div>`;
  const lenders = state.own.lending.filter(p => BigInt(p.shares) > 0n);
  $('#lender-positions').innerHTML = lenders.length ? lenders.map((p, at) => `<div class="position-item"><div>${esc(p.worth)}<small>Your lending balance</small></div><button class="button small subtle" data-row-action="unlend" data-list="lending" data-at="${state.own.lending.indexOf(p)}">Withdraw</button></div>`).join('') : '<span class="subtext">You have no lending balance in this market.</span>';
  const position = state.own.liquidity.find(p => BigInt(p.shares) > 0n);
  $('#relay-position').innerHTML = position ? `<div class="position-item"><div>${esc(position.worth)}<small>supplied to the market maker</small></div><button class="button small subtle" data-row-action="remliq" data-list="liquidity" data-at="${state.own.liquidity.indexOf(position)}">Remove</button></div>` : '<span class="subtext">You have no market-making liquidity in this market.</span>';
}

// ---- dialogs: each a ticket of its own, estimated by the plugin
let modalDraft = null, modalRound = 0;
async function updateModal() {
  const form = $('#modal form'); if (!form || !modalDraft) return;
  const round = ++modalRound, d = modalDraft(form);
  const got = await exchange.attempt('estimate', { draft: d });
  if (round !== modalRound || form !== $('#modal form')) return null;
  showEstimate($('#modal-estimate'), got, { submit: form.querySelector('button[type=submit]') });
  return got;
}
function openModal(title, html, makeDraft, label) {
  $('#modal-title').textContent = title; $('#modal-content').innerHTML = html;
  modalDraft = makeDraft; $('#modal form').dataset.label = label;
  $('#modal').showModal();
  return updateModal();
}
async function showCreate() {
  const m = live(), options = knownTokens().map(t => `<option value="${esc(t.id)}">${esc(t.symbol)} · token #${esc(t.id)}</option>`).join('');
  const info = t => t ? `${t.symbol} · ${t.precision} decimal places` : 'Enter any token number';
  await openModal('Create a new market', `<form id="create-form" class="modal-form"><div class="asset-action-note">Choose two assets and supply the initial buy and sell liquidity. You can create an independent market even when the same pair is already listed.</div><datalist id="native-token-options">${options}</datalist><div class="row"><label>Base token ID<input name="base" inputmode="numeric" list="native-token-options" value="${esc(m?.base.id ?? '')}" required><small id="create-base-info">${esc(info(m?.base))}</small></label><label>Quote token ID<input name="quote" inputmode="numeric" list="native-token-options" value="${esc(m?.quote.id ?? '')}" required><small id="create-quote-info">${esc(info(m?.quote))}</small></label></div><div class="row"><label>Base reserve<input name="base_amount" inputmode="decimal" placeholder="1.0" required></label><label>Quote reserve<input name="quote_amount" inputmode="decimal" placeholder="100.0" required></label></div><div class="row"><label>Minimum order size<input name="min_size" inputmode="decimal" value="${esc(m ? m.min_size.replace(/,/g, '') : '0.0001')}" required></label><label>Price increment<input name="price_step" inputmode="decimal" value="${esc(m ? m.price_step.replace(/,/g, '') : '1')}" required></label></div><div id="modal-estimate" class="estimate-box"></div><p class="small-note" style="padding:0">Both assets must be in your trading balance. You set the starting price with the amounts you supply. Margin is available when the selected assets are eligible.</p><button class="button primary" type="submit" data-keep-label="true">Create market</button></form>`,
    form => { const f = form.elements, id = text => /^\d{1,10}$/.test(text.trim()) && Number(text) <= 4294967295 ? Number(text) : 0; return draft('create_market', { market: 0, token: id(f.base.value), other: id(f.quote.value), amount: f.base_amount.value.trim(), second: f.quote_amount.value.trim(), lot: f.min_size.value.trim(), price: f.price_step.value.trim() }); }, 'Create market');
}
// Taking back lent funds, or removing liquidity: the row's shares, and how
// much of them, as text.
async function showShares(action, row) {
  const m = live(), remove = action === 'remliq', t = row.base ? m.base : m.quote;
  const got = await openModal(remove ? 'Remove liquidity' : `Withdraw ${t.symbol}`, `<form id="shares-form" class="modal-form"><div class="asset-action-note">${remove ? 'Choose the portion of your supplied liquidity to remove. Outstanding loans must remain fully backed.' : 'Withdrawals use available cash. Funds lent to borrowers become available when loans are repaid.'}</div><label>${remove ? 'Portion to remove' : 'Amount to withdraw'}<div class="input-wrap"><input name="amount" inputmode="decimal" value="${remove ? '100' : ''}" ${remove ? 'required' : 'placeholder="all of it"'}><span>${remove ? '%' : esc(t.symbol)}</span></div></label><div id="modal-estimate" class="estimate-box"></div><button class="button primary" type="submit" data-keep-label="true">${remove ? 'Remove liquidity' : 'Withdraw'}</button></form>`,
    form => draft(remove ? 'remove_liquidity' : 'unlend', { market: u64(row.market), side: Boolean(row.base), amount: form.elements.amount.value.trim(), owned: u64(row.shares) }), remove ? 'Remove liquidity' : 'Withdraw lending balance');
  // All of it, written out: the plugin's reading of an empty amount.
  if (!remove && got?.ok && got.value.amount && $('#shares-form') && !$('#shares-form').elements.amount.value) $('#shares-form').elements.amount.value = got.value.amount;
}
async function showRepay(row) {
  const m = live(), t = row.long ? m.quote : m.base;
  const got = await openModal('Repay margin loan', `<form id="repay-form" class="modal-form"><div class="asset-action-note">Repay the amount owed and release collateral. The financing charge is included. Owed: ${esc(row.owed)}; pledged: ${esc(row.collateral)}.</div><label>Amount to repay<div class="input-wrap"><input name="amount" inputmode="decimal" placeholder="all of it"><span>${esc(t.symbol)}</span></div></label><div id="modal-estimate" class="estimate-box"></div><button class="button primary" type="submit" data-keep-label="true">Repay & release collateral</button></form>`,
    form => draft('repay', { market: u64(row.market), side: Boolean(row.long), ticks: u64(row.price_ticks), amount: form.elements.amount.value.trim(), owned: u64(row.units) }), 'Repay margin loan');
  if (got?.ok && got.value.amount && $('#repay-form') && !$('#repay-form').elements.amount.value) $('#repay-form').elements.amount.value = got.value.amount;
}
// A row's own action, from the fields the plugin gave the row.
async function rowAction(action, row) {
  const market = u64(row.market);
  if (action === 'cancel') return act('Cancel order', 'cancel', { market, bid: row.bid, price: u64(row.price_ticks) });
  if (action === 'settle') return act('Receive order proceeds', 'settle', { market, bid: row.bid, price: u64(row.price_ticks) });
  if (action === 'cancelstop') return act('Cancel stop order', 'cancel_stop', { generation: u64(row.generation) });
  if (action === 'claimstop') return act('Return stop funds', 'claim_stop', { generation: u64(row.generation) });
  if (action === 'claim') return act('Receive position proceeds', 'claim', { market, long: row.long, price: u64(row.price_ticks) });
  // The dialogs are of the open market: a row of another one opens it first.
  if (key(row.market) !== key(state.market) && !await selectMarket(row.market)) return null;
  if (action === 'repay') return showRepay(row);
  return showShares(action, row);
}

// ---- the account dialog
function renderBalances() {
  if (!state.user) { $('#balances').innerHTML = '<tr><td colspan="5">Sign in to view your assets.</td></tr>'; return; }
  const ids = assetTokens();
  $('#balances').innerHTML = ids.map(id => {
    const t = token(id), held = state.funds.get(key(id)), reserved = state.reserved.get(key(id)), wallet = walletBalances.get(key(id));
    return `<tr><td><div class="asset-name">${coin(t)}<div><strong>${esc(t.symbol)}</strong><small>Token #${esc(id)}</small></div></div></td><td>${wallet ? esc(wallet) : `<a href="${esc(walletPage('/token/' + id))}" target="_blank" rel="noopener">in your wallet ↗</a>`}</td><td>${held ? esc(held.held_text) : '—'}</td><td class="committed-amount">${reserved ? esc(reserved.text) + (reserved.more ? '+' : '') : '—'}</td><td><div class="balance-buttons"><button class="button ghost" data-funds="deposit" data-token="${esc(id)}">Deposit</button><button class="button ghost" data-funds="withdraw" data-token="${esc(id)}">Withdraw</button></div></td></tr>`;
  }).join('') || '<tr><td colspan="5">No assets yet: open a market, or find a token by its number.</td></tr>';
  $('#asset-page-note').textContent = `${ids.length} assets shown: the tokens of the markets this page has read, and those you looked up. Reserved is of the open market${live() ? ` (${live().pair})` : ''}.`;
  for (const id of ids) if (!walletBalances.has(key(id))) walletBalance(id).then(text => { if (text && $('#account-dialog').open) renderBalances(); });
}
async function findAsset(text) {
  if (!/^\d{1,10}$/.test(text.trim()) || Number(text) > 4294967295 || Number(text) < 1) throw new Error('A token is its number.');
  const id = Number(text), found = await exchange.call('token', { id });
  if (!found) throw new Error(`There is no token #${id}.`);
  state.tokens.set(key(id), found); state.extraAssets.add(key(id));
  await readFunds([id]); renderBalances();
  return found;
}
const positionCalls = { orders: 'orders', stops: 'stops', loans: 'loans', lenders: 'lending', liquidity: 'liquidity' };
const positionScope = () => `${state.user || ''}:${$('#position-kind').value}:${$('#position-market').value.trim()}`;
async function loadOwnPositions(more = false) {
  if (!state.user) return;
  const kind = $('#position-kind').value, filter = $('#position-market').value.trim(), view = state.positions;
  if (filter && !/^\d{1,19}$/.test(filter)) { toast('A market is its number.', 'error'); return; }
  const scope = positionScope();
  if (!more || view.scope !== scope) Object.assign(view, { rows: [], more: null, read: false, scope });
  if (view.loading) return;
  view.loading = true; renderOwnPositions();
  const page = first(100, more ? view.more : null);
  const got = await exchange.attempt(positionCalls[kind], kind === 'stops' ? { page } : { market: u64(filter || 0), page });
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
  $('#own-position-rows').innerHTML = shown.length ? `<table class="data-table"><thead><tr><th>Market</th><th>Position</th><th>Amount / status</th><th></th></tr></thead><tbody>${shown.map(row => {
    const at = view.rows.indexOf(row), button = (action, label) => `<button class="button small subtle" data-row-action="${action}" data-list="positions" data-at="${at}">${label}</button>`;
    let detail = '', amount = '', action = '';
    if (kind === 'stops') { const armed = row.status === 'armed'; detail = `${row.sell ? 'Sell' : 'Buy'} stop · ${row.trigger}`; amount = `${armed ? row.remaining : [row.received && row.received + ' received', row.returned && row.returned + ' returned'].filter(Boolean).join(' · ') || '—'} · ${row.status.replace('_', ' ')}`; action = armed ? button('cancelstop', 'Cancel') : button('claimstop', 'Return proceeds'); }
    else if (kind === 'orders') { detail = `${row.bid ? 'Buy' : 'Sell'} · ${row.price}`; amount = [row.remaining && `${row.remaining} remaining`, row.proceeds && `earned ${row.proceeds}`].filter(Boolean).join(' · ') || row.status; action = (row.status === 'filled' ? '' : button('cancel', 'Cancel')) + button('settle', 'Receive proceeds'); }
    else if (kind === 'loans') { detail = `${row.long ? 'Long' : 'Short'} · liquidated at ${row.price}`; amount = row.active ? `${row.owed} owed · ${row.collateral} pledged` : `${row.surplus} to claim`; action = row.active ? button('repay', 'Repay') : button('claim', 'Close'); }
    else if (kind === 'lenders') { detail = `${row.base ? row.pair.split('/')[0] : row.pair.split('/')[1]} lending`; amount = row.worth; action = button('unlend', 'Withdraw'); }
    else { detail = 'Market making'; amount = row.worth; action = button('remliq', 'Remove'); }
    return `<tr><td>${esc(row.pair)}<small class="order-kind">#${esc(row.market)}</small></td><td>${esc(detail)}</td><td>${esc(amount)}</td><td>${action}<button class="button small ghost" data-select-market="${esc(row.market)}">Open market</button></td></tr>`;
  }).join('')}</tbody></table>` : view.read ? empty('No positions here', 'Choose another market or position type.') : '';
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
    return `<tr data-account-token="${esc(id)}"${asked === key(id) ? ' class="asked-for"' : ''}><td><div class="asset-name">${coin(t)}<div><strong>${esc(t.symbol)}</strong><small>Token #${esc(id)}</small></div></div></td><td>${held ? esc(held.held_text) : '—'}</td><td class="committed-amount">${reserved ? esc(reserved.text) + (reserved.more ? '+' : '') : '—'}</td><td><a data-wallet-account href="${esc(walletAccount(id))}">this account in your wallet ↗</a></td><td><div class="balance-buttons"><button class="button ghost" data-funds="deposit" data-token="${esc(id)}">Deposit</button><button class="button ghost" data-funds="withdraw" data-token="${esc(id)}">Withdraw</button></div></td></tr>`;
  }).join('') || '<tr><td colspan="5">No trading balance yet: open a market, then deposit.</td></tr>';
  $('#account-balances-note').innerHTML = `${account(thisApp(), { app: true })} holds these for you in the token ledger ${account('tokens2', { app: true })}, which is your wallet. Reserved is of the open market${live() ? ` (${esc(live().pair)})` : ''}.`;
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
  $('#history-rows').innerHTML = view.rows.map(r => `<tr${r.fresh ? ' class="fresh-row"' : ''} data-kind="${esc(r.kind)}"><td>${esc(r.when)}</td><td>${esc(r.pair)}</td><td><strong>${esc(r.title)}</strong>${r.role ? `<span class="role">${esc(r.role)}</span>` : ''}${r.note ? `<small>${esc(r.note)}</small>` : ''}</td><td>${esc(r.price) || '—'}</td><td>${esc(r.paid) || '—'}</td><td>${esc(r.received) || '—'}</td><td>${r.block ? esc(r.block) : '—'}</td></tr>`).join('')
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
function renderRecentActions() {
  const rows = state.activity.filter(a => a.account === state.user);
  $('#recent-actions').innerHTML = rows.map(a => `<div class="activity-item"><span>✓</span><div>${esc(a.label)}<small>${a.block ? `applied in block ${esc(a.block)}` : 'applied'}${a.id ? ` · ${esc(a.id)}` : ''}</small></div><time>${esc(new Date(a.time).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }))}</time></div>`).join('') || empty('No recent browser actions', 'Transactions sent from this browser appear here once applied.');
}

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
  if (!/^\d{1,19}$/.test(String(id).trim()) || BigInt(String(id).trim()) < 1n) { toast('A market is its number.', 'error'); return false; }
  if (!await openMarket(String(BigInt(String(id).trim())))) return false;
  history.replaceState(null, '', marketUrl(location.href, state.market));
  if ($('#account-dialog').open) $('#account-dialog').close();
  setView('trade');
  return true;
}
async function showFunds(mode, id) {
  state.ticket = mode; state.fundsToken = key(id);
  document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === mode));
  if ($('#account-dialog').open) $('#account-dialog').close();
  setView('trade'); renderTicket(); readFunds([Number(id)]);
  $('#ticket-content').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

// ---- a draft kept across a visit to the sign-in page (or the wallet)
function viewDraft() {
  const form = $('#ticket-content form');
  const fields = {}; if (form) for (const input of form.elements) if (input.name && input.type !== 'file') fields[input.name] = input.value;
  return { account: state.user, market: key(state.market || ''), ticket: state.ticket, type: state.type, side: state.side, fundsToken: state.fundsToken, fields, accountTab: state.accountTab, positionKind: $('#position-kind').value, positionMarket: $('#position-market').value, accountOpen: $('#account-dialog').open, chart: state.chart, interval: state.interval };
}
function rememberDraft() { try { sessionStorage.setItem('relay-draft', JSON.stringify(viewDraft())); } catch {} }
function storedDraft() { try { return JSON.parse(sessionStorage.getItem('relay-draft') || 'null'); } catch { return null; } }
function restoreDraft() {
  const kept = storedDraft(); sessionStorage.removeItem('relay-draft');
  // Somebody else's draft is not shown: a draft made signed out is anybody's.
  if (!kept || (kept.account && kept.account !== state.user)) return;
  state.ticket = ['spot', 'margin', 'deposit', 'withdraw'].includes(kept.ticket) ? kept.ticket : 'spot';
  state.type = ['market', 'limit', 'stop'].includes(kept.type) ? kept.type : 'market';
  state.side = kept.side === 'sell' ? 'sell' : 'buy'; state.fundsToken = kept.fundsToken;
  if (CANDLE_INTERVALS.includes(kept.interval)) { state.interval = kept.interval; $('#candle-resolution').value = String(kept.interval); }
  if (['price', 'depth'].includes(kept.chart)) { state.chart = kept.chart; document.querySelectorAll('[data-chart]').forEach(el => el.classList.toggle('active', el.dataset.chart === kept.chart)); }
  document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === state.ticket));
  renderTicket();
  const form = $('#ticket-content form');
  if (form) for (const [name, value] of Object.entries(kept.fields || {})) { const field = form.elements.namedItem(name); if (field && typeof value === 'string') field.value = value; }
  if (['deposit', 'withdraw'].includes(state.ticket)) updateFundsTicket(); else updateEstimates();
  if (['orders', 'stops', 'loans', 'lenders', 'liquidity'].includes(kept.positionKind)) $('#position-kind').value = kept.positionKind;
  if (typeof kept.positionMarket === 'string') $('#position-market').value = kept.positionMarket;
  if (kept.accountOpen && state.user) { $('#account-dialog').showModal(); selectAccountTab(kept.accountTab || 'assets'); }
  if (kept.account || Object.values(kept.fields || {}).some(Boolean)) toast('Your draft is as you left it. Review it before sending.');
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
  $('#ticket-content').dataset.ready = ''; renderTicket();
  restoreDraft();
  Object.assign(state.history, { rows: [], more: null, read: false, scope: null });
  if (accountRoute(location.pathname, location.search)) setView('account', { address: false });
  readLiveness();
}
async function initialize() {
  try { const recent = JSON.parse(localStorage.getItem('relay-recent-actions') || '[]'); state.activity = Array.isArray(recent) ? recent.filter(a => typeof a.label === 'string' && typeof a.account === 'string' && Number.isFinite(Date.parse(a.time))).slice(0, 100) : []; } catch {}
  // Subscribe first, then read: events are not replayed.
  exchange.on('market_changed', ({ market }) => { if (key(market) === state.market) readMarket(); });
  exchange.on('book_changed', ({ market }) => { if (key(market) === state.market) readBook(); });
  exchange.on('executed', ({ market }) => {
    if (key(market) !== state.market || $('#trade-view').hidden) return;
    if (state.bookView === 'trades') readTrades();
    if (state.chart === 'price' && !state.candles.get(`${state.market}:${state.interval}`)?.before) readCandles();
  });
  exchange.on('positions_changed', () => { readOwn(); if ($('#account-dialog').open && state.accountTab === 'positions' && state.positions.read) loadOwnPositions(); });
  exchange.on('funds_changed', () => { readFunds(); });
  exchange.on('history_added', ({ row }) => historyAdded(row));
  // News of the chain, as the host delivers it: no request is made for it.
  exchange.on('head_changed', () => { readLiveness(); });
  // The age on the footer's line counts up by this clock: a display clock, nothing is asked on it.
  setInterval(drawLiveness, 1000);
  window.addEventListener('popstate', () => setView(accountRoute(location.pathname, location.search) ? 'account' : 'trade', { address: false }));
  exchange.onState(drawHostState);
  exchange.onSession(() => { readEverything(); });
  exchange.onSessionChanged(() => { readSession(); });
  exchange.networkName().then(({ name }) => { if (name) $('#network-name').textContent = name.toUpperCase(); }).catch(() => {});
  $('#network-link').href = `${location.protocol}//${location.host.split('.').slice(1).join('.')}/`;
  // Back from the wallet: its `status` proves nothing and is not shown as
  // a result; the trading balances are read again and say what the chain says.
  const came = new URL(location.href), status = came.searchParams.get('status');
  if (status) { came.searchParams.delete('status'); history.replaceState(null, '', came.href); }
  await readEverything();
  if (status) toast('Back from your wallet. Your trading balance was read again: it shows what the chain says.');
}

$('#account-button').addEventListener('click', () => { if (!state.user) { signIn(); return; } renderAccount(); $('#account-dialog').showModal(); selectAccountTab(state.accountTab); });
$('#connect-account').addEventListener('click', () => signIn());
$('#logout').addEventListener('click', () => { location.href = lib.signInUrls.logOut(); });
$('#account').addEventListener('change', () => { const chosen = $('#account').value; if (chosen && chosen !== state.user) leaveFor(lib.signInUrls.switchTo(chosen)); });
// Coming back to the tab (from the wallet, or the sign-in page in another
// tab) is the user's act, not a timer: who is signed in and the trading
// balances are asked again, since a transfer made elsewhere is told to nobody.
window.addEventListener('focus', () => { if (!state.pending) readSession().then(() => readFunds()); });

document.addEventListener('click', async event => {
  if (event.target.closest('#funds-link')) { event.preventDefault(); await goMoveFunds(); return; }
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
  if (d.fundsPercent && $('#funds-form')) {
    const got = await exchange.attempt('estimate', { draft: draft('withdraw', { market: 0, token: Number(state.fundsToken), amount: `${d.fundsPercent}%` }) });
    if (got.ok && !got.value.problem) { $('#funds-form input[name=amount]').value = got.value.amount; updateFundsTicket(); } else toast(got.ok ? got.value.problem : got.error.message, 'error');
  }
  if (d.selectMarket) selectMarket(d.selectMarket);
  if (d.orderTab) { state.orderTab = d.orderTab; document.querySelectorAll('[data-order-tab]').forEach(el => el.classList.toggle('active', el === button)); if (live()) renderOrders(); }
  if (d.ticket) { state.ticket = d.ticket; document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el === button)); renderTicket(); }
  if (d.side) { state.side = d.side; renderTicket(); }
  if (d.type) { state.type = d.type; renderTicket(); }
  // A part of what is available: the plugin resolves it and says the amount.
  if (d.percent && $('#spot-form')) {
    const got = await exchange.attempt('estimate', { draft: ticketDraft(`${d.percent}%`) });
    if (got.ok && !got.value.problem) { $('#spot-form input[name=amount]').value = got.value.amount; updateEstimates(); } else toast(got.ok ? got.value.problem : got.error.message, 'error');
  }
  if (d.price && button.classList.contains('book-row')) {
    state.ticket = 'spot'; state.type = 'limit'; renderTicket();
    document.querySelectorAll('[data-ticket]').forEach(el => el.classList.toggle('active', el.dataset.ticket === 'spot'));
    const field = $('#spot-form input[name=price]'); if (field) { field.value = d.price.replace(/,/g, ''); updateEstimates(); }
  }
  if (d.action === 'liquidate') await act('Process liquidations', 'liquidate', { market: u64(state.market), max_events: 64 });
  if (d.action === 'process') await act('Process stop orders', 'process', { market: u64(state.market) });
  if (d.action === 'renew') await act('Renew lending term', 'renew', { market: u64(state.market) });
  if (d.rowAction) { const row = (d.list === 'positions' ? state.positions.rows : state.own[d.list])?.[Number(d.at)]; if (row) await rowAction(d.rowAction, row); }
});
document.addEventListener('submit', async event => {
  event.preventDefault();
  const form = event.target; if (state.pending) return;
  const f = new FormData(form), m = live();
  try {
    if (form.id === 'market-search-form') { await selectMarket(String(f.get('market'))); return; }
    if (form.id === 'asset-search-form') { await findAsset(String(f.get('token'))); return; }
    if (form.id === 'funds-form') { await goMoveFunds(); return; }
    if (form.closest('#modal')) {
      const d = modalDraft(form), created = form.id === 'create-form', before = new Set(state.catalog.map(row => key(row.id)));
      const receipt = await place(form.dataset.label, d);
      // The new market is found where the chain lists it (its number is the chain's to give).
      if (receipt && created) { await loadMarkets(); const made = state.catalog.filter(row => !before.has(key(row.id)) && row.base.id === d.token && row.quote.id === d.other); if (made.length === 1) await selectMarket(made[0].id); else { setView('markets'); toast('Market created. Find it in the list of markets, or among your liquidity positions.'); } }
      return;
    }
    if (!m) throw new Error('Create or select a funded market first.');
    if (form.id === 'spot-form') await place(state.type === 'limit' ? 'Place limit order' : state.type === 'stop' ? `Place ${state.side === 'sell' ? 'sell' : 'buy'} stop` : `${state.side === 'sell' ? 'Sell' : 'Buy'} ${m.base.symbol}`, ticketDraft());
    else if (form.id === 'margin-form') await place('Open margin loan', ticketDraft());
    else if (form.id === 'lend-form') await place('Supply lending vault', draft('lend', { side: f.get('base') === 'true', amount: String(f.get('amount')).trim() }));
    else if (form.id === 'liquidity-form') await place('Add relay liquidity', draft('add_liquidity', { amount: String(f.get('amount')).trim() }));
  } catch (error) { toast(error.message, 'error'); }
});
document.addEventListener('input', event => {
  if (event.target.closest('#funds-form')) updateFundsTicket();
  else if (event.target.closest('#ticket-content')) updateEstimates();
  if (event.target.closest('#liquidity-form')) updateLiquidityPreview();
  if (event.target.closest('#modal form')) updateModal();
});
$('#lend-asset').addEventListener('change', () => renderEarn());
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
document.addEventListener('change', async event => {
  const el = event.target;
  if (el.id === 'funds-token') { state.fundsToken = el.value; renderFunds(); readFunds([Number(el.value)]); return; }
  if (el.closest('#create-form') && ['base', 'quote'].includes(el.name)) {
    const info = $(`#create-${el.name}-info`), requested = el.value;
    info.textContent = 'Looking the token up…';
    const got = /^\d{1,10}$/.test(requested.trim()) ? await exchange.attempt('token', { id: Number(requested) }) : { ok: true, value: null };
    if (el.value !== requested) return;
    if (got.ok && got.value) { state.tokens.set(key(got.value.id), got.value); info.textContent = `${got.value.symbol} · ${got.value.precision} decimal places · #${got.value.id}`; }
    else info.textContent = got.ok ? `There is no token #${requested}.` : got.error.message;
    updateModal();
  }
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
