import test from 'node:test'
import assert from 'node:assert/strict'
import { workMeter } from '../src/rooms/work.ts'

test('sustained load raises the floor, steady traffic holds it and idle time lowers it lazily', () => {
  let now = 0
  const m = workMeter(1, { max: 4, target: 25 }, () => now)
  const run = (n: number, r: number) => {
    for (let i = 0; i < n; i++) {
      for (let k = 0; k < r; k++) m.observe()
      now += 1000
    }
    return m.bits()
  }
  assert.equal(run(2, 25), 1)
  assert.equal(run(1, 20), 1)
  assert.equal(run(2, 21), 1)
  assert.equal(run(1, 21), 2)
  assert.equal(run(9, 22), 4)
  assert.equal(run(9, 9), 4)
  assert.equal(run(1, 10), 4)
  assert.equal(run(9, 0), 4)
  assert.equal(run(1, 0), 3)
  now += 1e10
  assert.deepEqual(m.stats(), {
    floor: 1,
    bits: 1,
    max: 4,
    peak: 4,
    rises: 3,
    falls: 3,
  })
})
test('only a fresh strict majority can raise outgoing work one bit, never change admission', () => {
  let now = 100
  const m = workMeter(2, { max: 4, target: 10 }, () => now)
  const high = { work: 8, workUntil: 3100 },
    low = { work: 1, workUntil: 3100 }
  assert.equal(m.publish([high, low]), 2)
  assert.equal(m.publish([high, high, low]), 3)
  assert.equal(m.bits(), 2)
  assert.equal(workMeter(2, undefined, () => now).publish([high]), 2)
  now = 3100
  assert.equal(m.publish([high, high, low]), 2)
})
