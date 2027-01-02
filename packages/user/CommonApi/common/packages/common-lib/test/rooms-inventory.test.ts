import test from 'node:test'
import assert from 'node:assert/strict'
import './rooms-loader.ts'
import { signed, application } from './rooms-inventory-vectors.ts'
const { inventory, unpack, pack, encodeInventory, MAX_PACKET } =
  await import('../src/rooms/inventory.ts')

for (const [name, frame, app] of [
  ['signed', signed, false],
  ['application', application, true],
] as const) {
  test('Rust PSIO ↔ browser PSSZ inventory, ' + name, () => {
    const shifted = new Uint8Array(frame.length + 12).subarray(7, -5)
    shifted.set(frame)
    const decoded = unpack(shifted, !app, app)
    assert.ok(decoded)
    const { scope, effort, offers, wants, replies } = decoded
    assert.deepEqual(offers, [0n, 1n << 63n, (1n << 64n) - 1n, '11'.repeat(16)])
    assert.deepEqual(wants, [1n, '22'.repeat(16)])
    assert.equal(replies[0].line.buffer, shifted.buffer)
    assert.equal(replies[0].id, 'ab'.repeat(16))
    assert.deepEqual(pack(scope, offers, wants, replies, effort, app), frame)
    assert.equal(unpack(frame, !app, !app), undefined)
    // The final PSSZ list runs to the end of the datagram. A shorter
    // payload is a different body, checked by the room judge against its ID.
    const header = pack(scope, offers, wants, [], effort, app)
    assert.equal(
      unpack(frame.subarray(0, header.length - 1), !app, app),
      undefined,
    )
    assert.equal(
      unpack(frame.subarray(0, header.length + 1), !app, app),
      undefined,
    )
    assert.equal(
      unpack(Uint8Array.of(...frame, 0), !app, app)?.replies[0].line.length,
      7,
    )
  })
}

test('room policy limits combined IDs and advertised effort', () => {
  const packet = inventory.decode(signed)
  for (const change of [
    { offers: Array(32).fill(1n) },
    { wants: Array(32).fill(1n) },
    { effort: 0 },
    { effort: 9 },
  ])
    assert.equal(
      unpack(inventory.encodeChecked({ ...packet, ...change }), true),
      undefined,
    )
  assert.equal(unpack(signed), undefined)
  assert.equal(unpack(new Uint8Array(MAX_PACKET + 1)), undefined)
})

test('a batch keeps the longest prefix of ranked replies that fits', () => {
  const decoded = unpack(signed, true)
  assert.ok(decoded)
  const { scope, offers, wants, replies } = decoded
  const all = Array.from({ length: 16 }, (_, i) => ({
    ...replies[0],
    line: new Uint8Array(2500).fill(i),
  }))
  const { frame, count } = encodeInventory(scope, offers, wants, all)
  assert.ok(frame.length <= MAX_PACKET)
  assert.ok(count > 0 && count < all.length)
  assert.deepEqual(
    unpack(frame)?.replies.map((r) => r.line[0]),
    all.slice(0, count).map((r) => r.line[0]),
  )
  const packet = inventory.decode(frame)
  packet.replies.push(packet.replies[0])
  assert.ok(inventory.encodeChecked(packet).length > MAX_PACKET)
})

test('PSIO enforces field widths and list bounds on write and read', () => {
  const packet = inventory.decode(signed)
  for (const change of [
    { offers: Array(33).fill(0n) },
    { replies: Array(17).fill(packet.replies[0]) },
    { replies: [{ ...packet.replies[0], line: new Uint8Array(2501) }] },
  ]) {
    const value = { ...packet, ...change }
    assert.throws(() => inventory.encodeChecked(value))
    assert.equal(unpack(inventory.encode(value), true), undefined)
  }
  assert.throws(() =>
    inventory.encodeChecked({ ...packet, scope: new Uint8Array(31) }),
  )
})
