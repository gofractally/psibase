import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { decimal, timesStep, typed, u64, safeText } from '../src/amounts.js';

test('integers the plugin gave are written exactly, above Number precision too', () => {
  assert.equal(decimal(9007199254740993n, 8, 8, false), '90071992.54740993');
  assert.equal(decimal('1234567', 4), '123.4567');
  assert.equal(decimal(650000000n, 4, 2), '65,000');
  assert.equal(decimal('x', 2), '—');
});
test('a default price is a whole number of the plugin\'s price steps, written plainly', () => {
  assert.equal(timesStep(61750n, '1'), '61750');
  assert.equal(timesStep(61750n, '0.01'), '617.5');
  assert.equal(timesStep(3n, '0.0001'), '0.0003');
  assert.equal(timesStep(9007199254740993n, '0.01'), '90071992547409.93');
  assert.equal(timesStep(5n, '1,000'), '5000');
  assert.equal(timesStep(5n, 'n/a'), '');
});
test('a 64-bit integer goes to the plugin as a number only where it is one exactly', () => {
  assert.equal(u64('7'), 7);
  assert.equal(u64(9007199254740991n), 9007199254740991);
  assert.equal(u64('9007199254740993'), '9007199254740993');
});
test('text is escaped before it is put in markup', () => {
  assert.equal(safeText('<b a="1">&\'</b>'), '&lt;b a=&quot;1&quot;&gt;&amp;&#39;&lt;/b&gt;');
});
// The plugin is the one that reads a typed figure (client-plugin/src/ticket.rs
// `atoms`); its native tests run this same table against it. What the page
// owes each case: the text reaches the plugin as typed, less the spaces
// around it, so that the plugin's verdict IS the page's; and what the plugin
// writes back for an accepted one is plain enough for the wallet's link.
test('a typed figure reaches the plugin as typed: the shared table of cases (.1, 1., spaces, and what is refused)', async () => {
  const { cases } = JSON.parse(await readFile(new URL('../../client-plugin/tests/amount-cases.json', import.meta.url), 'utf8'));
  assert.ok(cases.length >= 30);
  for (const wanted of ['.1', '0.1', '1.', ' 1 ', '.', '', '-1', '1e3', '1,000', '18446744073709551615'])
    assert.ok(cases.some(c => c.text === wanted), `the table has ${JSON.stringify(wanted)}`);
  assert.ok(cases.some(c => c.refused?.includes('decimal places')));
  for (const c of cases) {
    assert.equal(typeof c.units === 'string', typeof c.refused !== 'string', `read or refused: ${JSON.stringify(c.text)}`);
    const sent = typed(c.text);
    assert.equal(sent, c.text.trim(), JSON.stringify(c.text));
    // nothing of the figure itself is touched: no zero put in front, no point or comma taken away
    assert.ok(c.text.includes(sent) && !/^\s|\s$/.test(sent), JSON.stringify(c.text));
    // an accepted one comes back from the plugin as digits with at most one point between digits:
    // what the wallet's link takes (links.js) and what a field can hold again
    if (c.units !== undefined) assert.match(c.plain, /^\d+(\.\d+)?$/, JSON.stringify(c.text));
  }
  assert.equal(typed(undefined), '');
  assert.equal(typed(null), '');
});
test('no field lets the browser judge a figure before the plugin does, and every draft is made of typed text', async () => {
  const page = await readFile(new URL('../src/app.js', import.meta.url), 'utf8') + await readFile(new URL('../index.html', import.meta.url), 'utf8');
  const inputs = [...page.matchAll(/<input\b[^>]*>/g)].map(m => m[0]);
  const figures = inputs.filter(i => /inputmode="decimal"/.test(i));
  assert.ok(figures.length >= 9, `fields of figures: ${figures.length}`);
  for (const input of figures) assert.ok(!/\b(type="number"|pattern=|step=|min=|max=|maxlength=)/.test(input), input);
  // the one field the browser reads as a number is the chart's depth range (a view setting, per cent, never sent anywhere;
  // a browser's number field takes ".1" too, and charts.js depthBounds reads it with Number)
  assert.deepEqual(inputs.filter(i => /type="number"/.test(i)).map(i => /id="([^"]+)"/.exec(i)?.[1]), ['depth-range']);
  assert.match(page, /for \(const text of \['price', 'amount', 'second', 'lot'\]\) d\[text\] = typed\(d\[text\]\)/);
  // and the page has no reader of its own
  assert.ok(!/parseFloat|Number\(f\.|Number\(form\.elements|\.valueAsNumber/.test(page));
});
