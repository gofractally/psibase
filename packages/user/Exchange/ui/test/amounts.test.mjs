import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decimal, timesStep, u64, safeText } from '../src/amounts.js';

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
