import { test } from 'node:test'
import assert from 'node:assert/strict'
import './rooms-loader.mjs'
const { carrier } = await import('../src/rooms/webrtc.mjs')
test('carrier isolates scoped channels, checks current membership and drops slow links', () => {
  const scope = '00'.repeat(32)
  let active = true,
    added = 0,
    removed = 0,
    received = 0,
    sent = 0
  const host = {
    routes: () => (active ? [scope] : []),
    receive: (peer, frame, route) => {
      assert.equal(route, scope)
      received++
    },
  }
  const channels = []
  const rtc = {
    addEventListener() {
      added++
    },
    removeEventListener() {
      removed++
    },
    createDataChannel(label, { ordered }) {
      const c = {
        label,
        ordered,
        readyState: 'open',
        bufferedAmount: 0,
        send() {
          sent++
        },
        close() {
          c.readyState = 'closed'
        },
      }
      channels.push(c)
      return c
    },
  }
  const a = carrier()
  a.attach(host, '2', rtc, true)
  const c = channels[0]
  const frame = new Uint8Array(100)
  assert.equal(a.send(null, frame, undefined, scope), 1)
  c.onmessage({ data: frame.buffer })
  assert.equal(received, 1)
  assert.equal(a.send(null, frame, undefined, 'ff'.repeat(32)), 0)
  c.bufferedAmount = 99999
  assert.equal(a.send(null, frame, undefined, scope), 0)
  c.bufferedAmount = 0
  active = false
  assert.equal(a.send(null, frame, undefined, scope), 0)
  a.detach('2')
  assert.equal(sent, 1)
  assert.equal(c.readyState, 'closed')
  assert.equal(added, removed)
})

test('a congested pull channel waits for bufferedamountlow and ignores stale channel callbacks', () => {
  const events = [],
    scope = '00'.repeat(32)
  const host = {
    routes: () => [scope],
    flow: (...args) => events.push(args),
    disconnect: (...args) => events.push(args),
  }
  const ch = {
    ordered: true,
    readyState: 'open',
    bufferedAmount: 24000,
    send() {},
    close() {},
  }
  const rtc = {
    addEventListener() {},
    removeEventListener() {},
    createDataChannel(label) {
      ch.label = label
      return ch
    },
  }
  const c = carrier(undefined, true)
  c.attach(host, '2', rtc, true)
  const f = new Uint8Array(1024)
  assert.equal(c.send('2', f, undefined, scope), 0)
  assert.equal(ch.bufferedAmountLowThreshold, 8192)
  ch.bufferedAmount = 0
  ch.onbufferedamountlow()
  assert.equal(c.send('2', f, undefined, scope), 1)
  c.detach('2')
  ch.onbufferedamountlow()
  assert.deepEqual(events, [['2', scope, false], ['2', scope, true], ['2']])
})
