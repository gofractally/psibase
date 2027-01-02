import test from 'node:test'
import assert from 'node:assert/strict'
import './rooms-loader.ts'
const { serviceStream } = await import('../src/rooms/public.ts')

test('a local subscription only accepts replies from Home for its id', (t) => {
  type Message = { id: string; op: string }
  const sent: [Message, string][] = [],
    received: Uint8Array[] = [],
    errors: unknown[] = []
  const parent = {
    postMessage(m: Message, origin: string) {
      sent.push([m, origin])
    },
  }
  const events = new EventTarget()
  for (const [key, value] of Object.entries({
    window: events,
    location: { origin: 'https://paint.example.test:8080' },
    parent,
  })) {
    const saved = Object.getOwnPropertyDescriptor(globalThis, key)
    Object.defineProperty(globalThis, key, { value, configurable: true })
    t.after(() =>
      saved
        ? Object.defineProperty(globalThis, key, saved)
        : Reflect.deleteProperty(globalThis, key),
    )
  }
  const stream = serviceStream(
    'brush',
    (v) => received.push(v),
    (e) => errors.push(e),
  )
  const data = new Uint8Array([42])
  stream.open(data)
  const [{ id }, origin] = sent[0]
  assert.equal(origin, 'https://home.example.test:8080')
  assert.deepEqual(sent[0][0], {
    dock: 1,
    type: 'service-stream',
    service: 'brush',
    op: 'open',
    id,
    data,
  })
  const reply = (source: object, origin: string, fields = {}) =>
    events.dispatchEvent(
      Object.assign(new Event('message'), {
        source,
        origin,
        data: { id, dock: 1, type: 'service-data', data, ...fields },
      }),
    )
  reply({}, origin)
  reply(parent, 'https://other.example.test')
  reply(parent, origin, { id: 'other' })
  reply(parent, origin, { data: 'wrong' })
  assert.equal(received.length, 0)
  reply(parent, origin)
  stream.write(data)
  reply(parent, origin, { type: 'service-end', reason: 'disabled' })
  stream.close()
  reply(parent, origin)
  stream.write(data)
  assert.deepEqual(received, [data])
  assert.equal(errors.length, 1)
  assert.deepEqual(
    sent.map(([v]) => v.op),
    ['open', 'write', 'close'],
  )
})
