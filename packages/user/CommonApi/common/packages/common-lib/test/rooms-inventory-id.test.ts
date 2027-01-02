import test from 'node:test'
import assert from 'node:assert/strict'
import './rooms-loader.ts'
import type { RoomEvent } from '../src/rooms/pull.ts'

const { BinaryId, IdMap, Probe, same } =
  await import('../src/rooms/inventory-id.ts')
const { inventory, pack, unpack } = await import('../src/rooms/inventory.ts')
const { pullStream } = await import('../src/rooms/pull.ts')
const { workMeter } = await import('../src/rooms/work.ts')
const { bytes, hex } = await import('../src/rooms/codec.ts')

test('reused binary probes retain all 64/128 bits across shifted and overwritten inputs', () => {
  const reader = inventory.validatedReader({ rejectUnknown: true })
  const scope = new Uint8Array(32)
  const probe = new Probe()
  const index = new IdMap<number>()
  for (const hi of [
    '0000000000000000',
    '0102030489abcdef',
    '8000000000000000',
    'ffffffffffffffff',
  ]) {
    const hint = BigInt('0x' + hi)
    const id = hi + 'fafbfdfef1f2f3f4'
    const encoded = pack(scope, [hint, id], [], [])
    const frame = new Uint8Array(encoded.length + 9).subarray(7, -2)
    frame.set(encoded)
    reader.read(frame, (packet) => {
      const first = packet.get('offers').at(0)
      const last = packet.get('exact_offers').at(0)
      const prefix = probe.read(first, false).retain(first)
      index.set(prefix, 1)
      const full = probe.read(last, true).retain(last)
      index.set(full, 2)
      assert.equal(index.get(probe.prefix), 1)
      assert.equal(index.get(probe), 2)
      assert.equal(index.get(probe.read(first, false)), 1)
      assert.equal(prefix.wireHint(), hint)
      assert.deepEqual(pack(scope, [prefix, full], [], []), encoded)
    })
    frame.fill(0)
    const expected = BinaryId.full(bytes(id))
    assert.equal(index.get(expected.prefix), 1)
    assert.equal(index.get(expected), 2)
    assert.equal(hex(index.find(expected)!.raw!), id)
    assert.equal(
      index.get(BinaryId.full(bytes(hi + 'fafbfdfef1f2f3f5'))),
      undefined,
    )
  }
  assert.equal(index.size, 8)
})

test('equal local bucket hashes preserve key width, FIFO eviction and deletion', () => {
  const first = BinaryId.full(bytes('00'.repeat(15) + '01'))
  const other = BinaryId.full(bytes('000000019e3779b1' + '00'.repeat(7) + '01'))
  const map = new IdMap<number>()
  map.set(first.prefix, 1)
  map.set(first, 2)
  map.set(other.prefix, 3)
  map.set(other, 4)
  map.set(BinaryId.full(first.raw!.slice()), 5)
  assert.equal(map.size, 4)
  assert.equal(map.get(first), 5)
  assert.equal(map.get(first.prefix), 1)
  assert.equal(map.get(other.prefix), 3)
  map.trim(3)
  assert.equal(map.find(first.prefix), undefined)
  assert.equal(map.first(), first)
  map.delete(other.prefix)
  map.delete(first)
  assert.equal(map.get(other), 4)
  map.clear()
  assert.equal(map.size, 0)
  assert.equal(map.find(other), undefined)
})

test('mixed datagrams apply policy atomically and only selected bodies survive asynchronous admission', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const now = () => 1000
  const scope = new Uint8Array(32)
  const out: Uint8Array[] = []
  const accepted: Uint8Array[] = []
  const id = '81ff223344556677' + '99'.repeat(8)
  const other = id.slice(0, 16) + '00'.repeat(8)
  const entry = { id, line: Uint8Array.of(1, 2, 3) }
  const events = new Map<string, RoomEvent>()
  const stream = pullStream(
    {
      scope,
      code: hex(scope),
      application: true,
      events,
      seen: new Map(),
      work: workMeter(1, undefined, now),
      pending: 0,
      ingress: new Map(),
      drops: { queue: 0, backpressure: 0 },
      p: {
        revision: 1,
        ttl: 60,
        keep: 5,
        maxBytes: 256,
        perSecond: 100,
        every: 10,
      },
    },
    {
      now,
      allowed: () => true,
      send: (_peer, packet) => out.push(packet),
      async admit({ line, binary }, valid) {
        await Promise.resolve()
        assert.ok(valid())
        assert.ok(same(binary, BinaryId.full(bytes(id))))
        accepted.push(line)
        return id
      },
    },
  )
  t.after(() => stream.close())
  stream.sync('peer')
  const receive = (frame: Uint8Array) => stream.receive('peer', frame)
  const bad = pack(
    scope,
    [id],
    [],
    [entry, { id: other, line: new Uint8Array() }],
    1,
    true,
  )
  assert.equal(receive(bad), false)
  assert.equal(receive(pack(scope.slice().fill(1), [id], [], [])), false)
  assert.equal(receive(pack(scope, [id], [], [], 2)), false)
  t.mock.timers.tick(50)
  assert.equal(out.length, 0)
  const ad = pack(scope, [id], [], [])
  assert.ok(receive(ad))
  ad.fill(0)
  t.mock.timers.tick(100)
  assert.deepEqual(unpack(out.shift()!, false, true)?.wants, [id])
  assert.ok(receive(pack(scope, [], [], [{ ...entry, id: other }], 1, true)))
  assert.equal(
    receive(
      pack(
        scope,
        [],
        [],
        [entry, { id: other, line: new Uint8Array() }],
        1,
        true,
      ),
    ),
    false,
  )
  const good = pack(scope, [], [], [entry], 1, true)
  assert.ok(receive(good))
  assert.ok(receive(good))
  good.fill(0)
  await Promise.resolve()
  assert.deepEqual(accepted, [entry.line])
})

test('eviction releases a reply but preserves suppression until each full ID expires', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let clock = 0
  const now = () => clock
  const tick = () => {
    clock += 160
    t.mock.timers.tick(160)
  }
  const events = new Map<string, RoomEvent>(),
    seen = new Map<string, number>()
  const scope = new Uint8Array(32)
  const sent: Uint8Array[] = []
  const stream = pullStream(
    {
      scope,
      code: hex(scope),
      application: true,
      events,
      seen,
      work: workMeter(1, undefined, now),
      pending: 0,
      ingress: new Map(),
      drops: { queue: 0, backpressure: 0 },
      p: {
        revision: 1,
        ttl: 60,
        keep: 5,
        maxBytes: 256,
        perSecond: 100,
        every: 10,
      },
    },
    {
      now,
      allowed: () => true,
      send: (_peer, packet) => sent.push(packet),
      admit: async () => undefined,
    },
  )
  t.after(() => stream.close())
  stream.sync('peer')
  function add(suffix: string) {
    const id = '8182838485868788' + suffix.repeat(8)
    const line = Uint8Array.of(1, 2)
    const event = {
      id,
      at: 0,
      expires: 60_000,
      author: 'maker',
      bytes: line,
      tick: 0,
      line,
    }
    events.set(id, event)
    seen.set(id, 60_000)
    stream.learned(event)
    return event
  }
  const a = add('00'),
    b = add('ff')
  tick()
  assert.deepEqual(unpack(sent.shift()!, false, true)?.offers.sort(), [
    a.id,
    b.id,
  ])
  events.delete(a.id)
  stream.discard(a)
  assert.ok(stream.receive('peer', pack(scope, [a.id], [a.id, b.id], [])))
  tick()
  const reply = unpack(sent.shift()!, false, true)
  assert.deepEqual(
    reply?.replies.map((x) => x.id),
    [b.id],
  )
  assert.deepEqual(reply?.wants, [])
  seen.delete(a.id)
  stream.forget(a.id)
  assert.ok(stream.receive('peer', pack(scope, [a.id, b.id], [], [])))
  tick()
  assert.deepEqual(unpack(sent.shift()!, false, true)?.wants, [a.id])
  assert.equal(sent.length, 0)
})
