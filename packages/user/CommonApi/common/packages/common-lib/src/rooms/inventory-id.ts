import type { PsszCursor } from '../../../../../../../../external/psio/js/src/pssz.ts'

// A hint is the first eight digest bytes interpreted as a big-endian integer.
// PSSZ writes that u64 little-endian and exact IDs in digest order.
// Keep the words and the map bucket within the runtime's small-integer range.
class Key {
  a = 0
  b = 0
  c = 0
  d = 0
  e = 0
  f = 0
  g = 0
  h = 0
  exact = false
}

const reverse = (n: number) => (n >>> 8) | ((n & 255) << 8)

export function same(a: Key, b: Key) {
  return (
    a.a === b.a &&
    a.b === b.b &&
    a.c === b.c &&
    a.d === b.d &&
    a.exact === b.exact &&
    (!a.exact || (a.e === b.e && a.f === b.f && a.g === b.g && a.h === b.h))
  )
}

export class BinaryId extends Key {
  readonly raw?: Uint8Array
  readonly prefix: BinaryId
  private encoded?: bigint

  constructor(source: Key | Uint8Array) {
    super()
    if (source instanceof Uint8Array) {
      const v = new DataView(
        source.buffer,
        source.byteOffset,
        source.byteLength,
      )
      this.a = v.getUint16(0)
      this.b = v.getUint16(2)
      this.c = v.getUint16(4)
      this.d = v.getUint16(6)
      this.e = v.getUint16(8)
      this.f = v.getUint16(10)
      this.g = v.getUint16(12)
      this.h = v.getUint16(14)
      this.exact = true
      this.raw = source
      this.prefix = new BinaryId(this)
    } else {
      this.a = source.a
      this.b = source.b
      this.c = source.c
      this.d = source.d
      this.prefix = this
    }
  }

  static full(raw: Uint8Array) {
    return new BinaryId(raw)
  }

  wireHint() {
    return (this.encoded ??=
      (BigInt(this.a * 65536 + this.b) << 32n) |
      BigInt(this.c * 65536 + this.d))
  }
}

// A probe is valid only until the next read. Only independent snapshots
// may enter a queue or survive the reader callback.
export class Probe extends Key {
  readonly prefix = new Key()

  read(value: PsszCursor, exact: boolean) {
    this.exact = exact
    this.prefix.a = this.a = exact ? reverse(value.uint16(0)) : value.uint16(6)
    this.prefix.b = this.b = exact ? reverse(value.uint16(2)) : value.uint16(4)
    this.prefix.c = this.c = exact ? reverse(value.uint16(4)) : value.uint16(2)
    this.prefix.d = this.d = exact ? reverse(value.uint16(6)) : value.uint16(0)
    if (exact) {
      this.e = reverse(value.uint16(8))
      this.f = reverse(value.uint16(10))
      this.g = reverse(value.uint16(12))
      this.h = reverse(value.uint16(14))
    }
    return this
  }

  retain(value: PsszCursor) {
    return this.exact
      ? BinaryId.full(new Uint8Array(value.bytes()))
      : new BinaryId(this)
  }
}

// Always compare the entire key within a bucket. A collision must not
// replace a different entry or move it in the FIFO.
const bucket = (id: Key) =>
  (Math.imul((id.a << 16) | id.b, 0x9e3779b1) ^
    ((id.c << 16) | id.d) ^
    (id.exact
      ? Math.imul((id.e << 16) | id.f, 0x85ebca77) ^ ((id.g << 16) | id.h) ^ 1
      : 0)) &
  0x3fffffff

export class IdMap<V> {
  private readonly index = new Map<number, BinaryId | BinaryId[]>()
  private readonly ordered = new Map<BinaryId, V>()

  find(key: Key) {
    const ids = this.index.get(bucket(key))
    if (Array.isArray(ids)) {
      for (let i = 0; i < ids.length; ++i) if (same(key, ids[i])) return ids[i]
    } else if (ids && same(key, ids)) return ids
    return undefined
  }

  get(key: Key) {
    const id = this.find(key)
    return id && this.ordered.get(id)
  }

  set(key: BinaryId, value: V) {
    const found = this.find(key)
    if (!found) {
      const n = bucket(key)
      const ids = this.index.get(n)
      if (Array.isArray(ids)) ids.push(key)
      else this.index.set(n, ids ? [ids, key] : key)
    }
    this.ordered.set(found ?? key, value)
  }

  delete(key: Key) {
    const id = this.find(key)
    if (!id) return
    const n = bucket(id)
    const ids = this.index.get(n)
    if (Array.isArray(ids)) {
      ids.splice(ids.indexOf(id), 1)
      if (ids.length === 1) this.index.set(n, ids[0])
    } else this.index.delete(n)
    this.ordered.delete(id)
  }

  get size() {
    return this.ordered.size
  }
  [Symbol.iterator]() {
    return this.ordered.entries()
  }
  first() {
    return this.ordered.keys().next().value!
  }
  trim(limit: number) {
    while (this.size > limit) this.delete(this.first())
  }
  clear() {
    this.index.clear()
    this.ordered.clear()
  }
}
