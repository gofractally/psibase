import { test } from 'node:test'
import assert from 'node:assert/strict'
import './rooms-loader.ts'
import type { RoomHost } from '../src/rooms/webrtc.ts'

type Channel = {
  label: string
  ordered: boolean
  readyState: string
  bufferedAmount: number
  bufferedAmountLowThreshold?: number
  onbufferedamountlow?(): void
  onmessage?(event: { data: ArrayBuffer }): void
  send(): void
  close(): void
}

const idleHost: RoomHost = {
  routes: () => [],
  flow() {},
  sync() {},
  disconnect() {},
  receive: () => false,
}
const { carrier } = await import('../src/rooms/webrtc.ts')
test('carrier isolates scoped channels, checks current membership and drops slow links', () => {
  const scope = '00'.repeat(32)
  let active = true,
    added = 0,
    removed = 0,
    received = 0,
    sent = 0
  const host: RoomHost = {
    ...idleHost,
    routes: () => (active ? [scope] : []),
    receive: (_peer, _frame, route) => {
      assert.equal(route, scope)
      received++
      return true
    },
  }
  const channels: Channel[] = []
  const rtc = {
    addEventListener() {
      added++
    },
    removeEventListener() {
      removed++
    },
    createDataChannel(label: string, { ordered }: { ordered: boolean }) {
      const c: Channel = {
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
  a.attach(host, '2', rtc as unknown as RTCPeerConnection, true)
  const c = channels[0]
  const frame = new Uint8Array(100)
  assert.equal(a.send(null, frame, undefined, scope), 1)
  assert.ok(c.onmessage)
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
  const events: unknown[][] = [],
    scope = '00'.repeat(32)
  const host: RoomHost = {
    ...idleHost,
    routes: () => [scope],
    flow: (...args) => events.push(args),
    disconnect: (...args) => events.push(args),
  }
  const ch: Channel = {
    label: '',
    ordered: true,
    readyState: 'open',
    bufferedAmount: 24000,
    send() {},
    close() {},
  }
  const rtc = {
    addEventListener() {},
    removeEventListener() {},
    createDataChannel(label: string) {
      ch.label = label
      return ch
    },
  }
  const c = carrier(undefined, true)
  c.attach(host, '2', rtc as unknown as RTCPeerConnection, true)
  const f = new Uint8Array(1024)
  assert.equal(c.send('2', f, undefined, scope), 0)
  assert.equal(ch.bufferedAmountLowThreshold, 8192)
  ch.bufferedAmount = 0
  assert.ok(ch.onbufferedamountlow)
  ch.onbufferedamountlow()
  assert.equal(c.send('2', f, undefined, scope), 1)
  c.detach('2')
  ch.onbufferedamountlow()
  assert.deepEqual(events, [['2', scope, false], ['2', scope, true], ['2']])
})
