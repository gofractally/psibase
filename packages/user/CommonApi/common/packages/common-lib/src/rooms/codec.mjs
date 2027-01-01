// Host-side binding. Only a room host keeps the signer, keys and transport.
export const hex = (a) =>
  a.toHex?.() ?? Array.from(a, (x) => x.toString(16).padStart(2, '0')).join('')
export function bytes(s) {
  if (typeof s !== 'string' || !/^(?:[a-f0-9]{2})+$/.test(s))
    throw Error('Invalid hex')
  if (Uint8Array.fromHex) return Uint8Array.fromHex(s)
  return Uint8Array.from(s.match(/../g), (b) => parseInt(b, 16))
}
export function join(...a) {
  const out = new Uint8Array(a.reduce((n, u) => n + u.length, 0))
  let offset = 0
  for (const u of a) {
    out.set(u, offset)
    offset += u.length
  }
  return out
}
const int = (n, width) => {
  const a = new Uint8Array(width)
  if (BigInt(n) < 0n || BigInt(n) >= 1n << BigInt(8 * width))
    throw Error('Integer outside field')
  const v = new DataView(a.buffer)
  if (width === 8) v.setBigUint64(0, BigInt(n), true)
  else v['setUint' + width * 8](0, n, true)
  return a
}
export const u64 = (n) => int(n, 8),
  u32 = (n) => int(n, 4)
export const rand = (n) => crypto.getRandomValues(new Uint8Array(n))
export const hash = async (s) =>
  new Uint8Array(
    await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s)),
  )
// Short routing identifier for an open room. The full key must still
// verify the signed, scope-bound line. This id conveys no account rights.
// Only immutable public key material is shared. Neither cache carries
// permissions, validation results or replay state.
function cached(map, key, make) {
  let item = map.get(key)
  if (!item) {
    if (map.size >= 1024) map.delete(map.keys().next().value)
    item = make().catch((error) => {
      if (map.get(key) === item) map.delete(key)
      throw error
    })
    map.set(key, item)
  }
  return item
}
const ids = new Map(),
  imported = new Map()
const curve = { name: 'ECDSA', namedCurve: 'P-256' }
const verification = { name: 'ECDSA', hash: 'SHA-256' }
function importPublic(key) {
  return cached(imported, key, () =>
    crypto.subtle.importKey('raw', bytes(key), curve, false, ['verify']),
  )
}
export async function publicId(key) {
  if (key.length !== 33 || ![2, 3].includes(key[0]))
    throw Error('Invalid session key')
  return cached(ids, hex(key), async () => {
    const digest = await crypto.subtle.digest('SHA-256', key)
    return new DataView(digest).getBigUint64(0, true).toString()
  })
}
// Only the host resolves a block number to the final block ID and time.
// No ID, clock, or effort supplied by the peer is a source of authority.
function anchor(policy, block) {
  if (!policy.work) return Uint8Array.of(0)
  const a = policy.start?.(block)
  if (
    !a ||
    (block !== undefined && block !== a.block) ||
    !Number.isInteger(a.block) ||
    a.block < 1 ||
    a.block > 0xffffffff ||
    !Number.isSafeInteger(a.madeMs) ||
    a.madeMs < 0 ||
    !(a.id instanceof Uint8Array) ||
    a.id.length !== 32
  )
    return null
  return join([policy.work], u32(a.block), a.id, u64(a.madeMs))
}
export async function judge(module, backend = 'auto') {
  if (!['auto', 'webcrypto', 'wasm'].includes(backend))
    throw Error('Unknown verifier')
  const { exports: vm } = await WebAssembly.instantiate(module, {})
  function call(...parts) {
    let size = 0
    for (const part of parts) size += part.length
    if (size > 4096) return null
    const base = vm.buffer()
    const input = new Uint8Array(vm.memory.buffer, base, size)
    let at = 0
    for (const part of parts) {
      input.set(part, at)
      at += part.length
    }
    const n = vm.execute(size)
    // Scratch is reused by the next call, even during an outstanding verify.
    return n ? new Uint8Array(vm.memory.buffer, base, n).slice() : null
  }
  const seed = rand(32)
  const key = hex(call([0], seed))
  seed.fill(0)
  let native = backend !== 'wasm'
  function decode(a) {
    const d = new DataView(a.buffer, a.byteOffset, a.byteLength)
    const parents = Array.from({ length: a[42] }, (_, i) =>
      hex(a.subarray(43 + i * 16, 59 + i * 16)),
    )
    return {
      id: hex(a.subarray(0, 16)),
      rate: Number(d.getBigUint64(16, true)),
      expires: Number(d.getBigUint64(24, true)),
      at: Number(d.getBigUint64(32, true)),
      tick: d.getUint16(40, true),
      parents,
      bytes: a.subarray(43 + 16 * parents.length),
    }
  }
  const api = {
    key,
    get backend() {
      return native ? 'webcrypto' : 'wasm'
    },
    sign(
      scope,
      actor,
      version,
      stamp,
      tick,
      life,
      parents,
      body,
      policy = {},
      check = () => {},
    ) {
      const start = anchor(policy)
      if (!start) throw Error('No work anchor')
      const header = [
        [1],
        policy.work ? new Uint8Array(scope) : scope,
        u64(actor),
        u32(version),
        u64(stamp),
        u32(life),
        start,
      ]
      const tail = [
        int(tick, 2),
        rand(16),
        [parents.length],
        ...parents.map(bytes),
        // Mining yields between attempts. Snapshot caller-owned inputs then.
        policy.work ? new Uint8Array(body) : body,
      ]
      const batch = (first) => call(...header, u64(first), ...tail)
      if (!policy.work) return batch(0)
      return (async () => {
        for (let first = 0; first < 32 * 2 ** policy.work; first += 8) {
          check()
          const frame = batch(first)
          if (!frame || frame.length !== 1) return frame
          await new Promise((resolve) => setTimeout(resolve, 0))
        }
        throw Error('Work budget exhausted')
      })()
    },
    // Synchronous WASM reference for unsupported engines and parity tests.
    check(...args) {
      const result = prepare(2, ...args)
      return result ? decode(result) : null
    },
    async verify(...args) {
      const request = prepare(3, ...args)
      if (!request || request.length < 110) return null
      const end = 66 + new DataView(request.buffer).getUint16(64, true)
      if (end <= 66 || end + 44 > request.length) return null
      // This timestamp comes from the canonical parser but is not yet
      // authenticated. It can only cause rejection, never admission.
      const expires = Number(
        new DataView(request.buffer).getBigUint64(end + 24, true),
      )
      if (args[3] + (args[4].minRemainingMs || 0) >= expires) {
        args[8]?.()
        return null
      }
      const eligible = args[9]
      const id = hex(request.subarray(end, end + 16))
      const length = request.length - end - 43 - 16 * request[end + 42]
      const accept = () => !eligible || eligible(id, length, expires)
      if (!accept()) return null
      if (!native) return api.check(...args)
      // Capture the key and the copied WASM output before yielding. Only
      // the verified branch can decode an event for admission by the host.
      try {
        const pub = await importPublic(args[2].key)
        if (!accept()) return null
        if (
          !(await crypto.subtle.verify(
            verification,
            pub,
            request.subarray(0, 64),
            request.subarray(66, end),
          ))
        )
          return null
        return decode(request.subarray(end))
      } catch {
        return null
      }
    },
  }
  function prepare(op, scope, actor, member, time, policy, rate, repair, line) {
    if (!member || !member.key || member.banned) return null
    if (line.length < 6) return null
    const block = new DataView(line.buffer, line.byteOffset).getUint32(0, true)
    const start = anchor(policy, block)
    if (!start) return null
    const flags =
      1 |
      (member.admin ? 4 : 0) |
      (policy.adminsOnly ? 8 : 0) |
      (repair ? 16 : 0)
    return call(
      [op],
      scope,
      u64(actor),
      u32(member.version),
      u64(time),
      u32(policy.ttl),
      start,
      bytes(member.key),
      u64(rate),
      u64(policy.every),
      [flags],
      u64(member.joined || 0),
      u64(policy.wait || 0),
      u64(member.setMs ?? 0),
      line,
    )
  }
  // Test the actual compressed key format and a locally signed line once
  // per session. Never choose a fallback from a peer's signature result.
  if (native) {
    const scope = new Uint8Array(32)
    const line = api.sign(scope, 1, 1, 10000, 0, 1, [], Uint8Array.of(1))
    const probe = await api.verify(
      scope,
      1,
      { key, version: 1 },
      10000,
      { every: 1000, ttl: 1 },
      0,
      false,
      line,
    )
    if (!probe) {
      if (backend === 'webcrypto')
        throw Error('Native signature check unavailable')
      native = false
    }
  }
  return api
}
