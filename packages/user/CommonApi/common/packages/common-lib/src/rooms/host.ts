// The host owns the authenticated caller, membership source and carrier.
// Only the object returned by forApp() crosses the local permission boundary.
import { workMeter, policyAt } from './work.ts'
import { pullStream } from './pull.ts'
import { inventoryScope, MAX_PACKET } from './inventory.ts'
import { judge, hash, join, hex, bytes, u64, rand, publicId } from './codec.ts'

import type { RoomRef, RoomOptions, RoomAdmission } from '../rooms.ts'
import type { Member } from './codec.ts'
import type { Policy } from './work.ts'
import type { BinaryId } from './inventory-id.ts'
import type { RoomEvent } from './pull.ts'
import type { carrier } from './webrtc.ts'

export type RoomIdentity =
  | Awaited<ReturnType<typeof judge>>
  | { key: string; backend: 'application' }
interface HostOptions {
  module?: WebAssembly.Module
  identity?: RoomIdentity
  openGossip?: boolean
  admit?: RoomAdmission
  priority?: RoomOptions['priority']
  chain: string
  actor: string
  member(id: string, room: string): Member | null | undefined
  policy(ref: RoomRef): Policy | undefined
  grant(app: string, ref: RoomRef, access: string): boolean
  send: ReturnType<typeof carrier>['send']
  now?: () => number
}
interface HistoryRequest {
  token: string
  until: number
  left: number
}
interface Expected {
  id: string
  valid(): boolean
  binary: BinaryId
}
interface Stream {
  code: string
  scope: Uint8Array
  p: Policy
  ref: RoomRef
  work: ReturnType<typeof workMeter>
  application: boolean
  stamps: Map<string, { at: number; until: number }>
  pending: number
  drops: Record<string, number>
  generation: bigint
  events: Map<string, RoomEvent>
  seen: Map<string, number>
  rates: Map<string, number>
  ingress: Map<string, number>
  attempts: Map<string, number>
  repair: Map<string, number>
  asks: Map<string, HistoryRequest>
  pull?: ReturnType<typeof pullStream>
  cleanup?: ReturnType<typeof setTimeout>
  cleanupAt?: number
}
type Listener = (reason: string, id?: string) => void
interface Handle {
  s: Stream
  app: string
  access: string
  signal: Listener
  close(): void
}

const order = (a: RoomEvent, b: RoomEvent) =>
  a.at - b.at || a.tick - b.tick || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0)
const valid = (n: number, limit: number) =>
  Number.isSafeInteger(n) && n > 0 && n <= limit
function budget(
  map: Map<string, number>,
  key: string,
  now: number,
  ms: number,
  burst: number,
) {
  const next = map.get(key) ?? 0
  if (next > now + (burst - 1) * ms) return false
  map.set(key, Math.max(now, next) + ms)
  return true
}
function policyFor(p: Policy | undefined) {
  if (
    !p ||
    (p.work !== undefined &&
      !Object.is(p.work, false) &&
      p.work !== 0 &&
      (!valid(p.work, 8) || typeof p.start !== 'function')) ||
    (p.adaptive !== undefined &&
      (!p.work ||
        !valid(p.adaptive?.max, 8) ||
        p.adaptive.max < p.work ||
        !valid(p.adaptive.target, p.perSecond))) ||
    !valid(p.revision, 0xffffffff) ||
    !valid(p.maxBytes, 960) ||
    !valid(p.ttl, 86400) ||
    !valid(p.keep, 2000) ||
    (p.minRemainingMs !== undefined &&
      !valid(p.minRemainingMs, p.ttl * 1000 - 1)) ||
    !valid(p.every, 3600000) ||
    !valid(p.perSecond, 1000)
  )
    throw Error('Unsupported room channel policy')
  return Object.freeze({
    ...p,
    adaptive: p.adaptive && Object.freeze({ ...p.adaptive }),
  })
}
const LIVE = 0,
  ASK = 1,
  HISTORY = 2
const nonzero = (id: string) =>
  /^[1-9][0-9]{0,19}$/.test(id) && BigInt(id) < 1n << 64n
export async function createHost({
  module,
  identity,
  openGossip = false,
  admit,
  priority,
  chain,
  actor,
  member,
  policy,
  grant,
  send,
  now = Date.now,
}: HostOptions) {
  actor = String(actor)
  if (!nonzero(actor) || typeof chain !== 'string' || !chain)
    throw Error('Missing channel identity')
  const application = admit !== undefined
  if (application && (!openGossip || typeof admit !== 'function' || !identity))
    throw Error('Application admission needs a public routing identity')
  if (!identity && !module) throw Error('Missing room verifier')
  const core = identity ?? (await judge(module!))
  if (openGossip && actor !== (await publicId(bytes(core.key))))
    throw Error('Session key does not match actor')
  const streams = new Map<string, Stream>(),
    handles = new Set<Handle>()
  let stopped = false
  function standing(id: string, ref: RoomRef) {
    const row = member(id, ref.room)
    return row &&
      !row.banned &&
      valid(row.version, 0xffffffff) &&
      /^[a-f0-9]{66}$/.test(row.key)
      ? row
      : null
  }
  function permitted(h: Handle) {
    const row = standing(actor, h.s.ref)
    const p = policy(h.s.ref)
    return (
      !stopped &&
      handles.has(h) &&
      row?.key === core.key &&
      p &&
      (p.work || 0) === (h.s.p.work || 0) &&
      (p.incarnation || '') === (h.s.p.incarnation || '') &&
      p.revision === h.s.p.revision &&
      grant(h.app, h.s.ref, h.access)
    )
  }
  function notify(s: Stream, id?: string) {
    s.generation++
    for (const h of handles) if (h.s === s) h.signal('changed', id)
  }
  function discard(s: Stream, e: RoomEvent) {
    s.events.delete(e.id)
    s.pull?.discard(e)
    try {
      e.priority?.release?.()
    } catch {
      /* cleanup must remain independent of the local policy */
    }
  }
  function trim(s: Stream, time: number) {
    let dirty = false
    for (const e of s.events.values())
      if (
        e.expires <= time ||
        (!openGossip &&
          (standing(e.author, s.ref)?.key !== e.key ||
            standing(e.author, s.ref)?.version !== e.version))
      ) {
        discard(s, e)
        dirty = true
      }
    for (const map of [
      s.ingress,
      s.rates,
      s.stamps,
      s.repair,
      s.asks,
      s.seen,
      s.attempts,
    ])
      for (const [k, v] of map)
        if ((typeof v === 'number' ? v : v.until) <= time) {
          map.delete(k)
          if (map === s.seen) s.pull?.forget(k)
        }
    if (dirty) notify(s)
  }
  // Ephemeral channels must release payloads even when nobody sends or
  // requests another line. Batch nearby cleanup work behind a single timer.
  // Reads, inventory and repair always enforce the exact deadline themselves.
  function expireIdle(s: Stream, deadline: number) {
    if (
      (!s.p.minRemainingMs && !openGossip) ||
      deadline >= (s.cleanupAt ?? Infinity)
    )
      return
    clearTimeout(s.cleanup)
    const delay = Math.max(100, deadline - now())
    s.cleanupAt = deadline
    s.cleanup = setTimeout(() => {
      s.cleanupAt = undefined
      if (stopped || streams.get(s.code) !== s) return
      trim(s, now())
      let next = Infinity
      for (const expiry of s.seen.values()) next = Math.min(next, expiry)
      expireIdle(s, next)
    }, delay)
    ;(s.cleanup as { unref?(): void }).unref?.()
  }
  function sweep() {
    for (const h of handles) if (!permitted(h)) h.close()
    for (const s of streams.values()) trim(s, now())
  }
  function ordered(s: Stream) {
    return [...s.events.values()].sort(order)
  }
  async function insert(
    s: Stream,
    time: number,
    author: string,
    line: Uint8Array,
    history: boolean,
    origin: string | null,
    proof: Member | null,
    request?: HistoryRequest | null,
    publisher?: Handle | null,
    expected?: Expected,
    stillPublishing: () => boolean = () => true,
  ) {
    const current = proof || standing(author, s.ref)
    if (!current) return
    if (s.pending >= (s.p.minRemainingMs && !publisher ? 8 : 64)) {
      s.drops.busy++
      return
    }
    const row = { ...current }
    if (
      line.length > 2500 ||
      s.seen.size >= 8192 ||
      (s.rates.size >= 4096 && !s.rates.has(author))
    )
      return
    // Each check owns its WASM result across the await. Reserve neither
    // actor quota nor an event ID until the signature is authenticated.
    if (!('verify' in core)) return
    let result
    ++s.pending
    try {
      if (!history && time < (s.rates.get(author) ?? 0)) return
      let validation: Policy | null = s.p
      if (s.p.work) {
        if (line.length < 6) return
        const block = new DataView(line.buffer, line.byteOffset).getUint32(
          0,
          true,
        )
        if (!block) return
        validation = await policyAt(s.p, s.work.bits(), block)
        if (
          !validation ||
          stopped ||
          (expected && !expected.valid()) ||
          (publisher && !stillPublishing())
        )
          return
      }
      result = await core.verify(
        s.scope,
        author,
        row,
        time,
        validation,
        s.rates.get(author) || 0,
        history,
        line,
        () => s.drops.stale++,
        (id, length, expiry) => {
          // Read-only admission preview. Never charge another author's quota
          // or reserve an ID on the authority of unauthenticated bytes.
          if (expected && (id !== expected.id || !expected.valid()))
            return false
          if (stopped || length > s.p.maxBytes || s.seen.has(id)) return false
          if (now() + (s.p.minRemainingMs || 0) >= expiry) {
            s.drops.stale++
            return false
          }
          if (history)
            return (
              !!request &&
              request === s.asks.get(origin!) &&
              now() < request.until
            )
          const ms = 1000 / s.p.perSecond
          return (
            time >= (s.rates.get(author) ?? 0) &&
            (s.ingress.get('channel') ?? 0) <=
              time + (Math.min(s.p.perSecond, 8) - 1) * ms
          )
        },
      )
    } finally {
      --s.pending
    }
    if (!result || stopped || streams.get(s.code) !== s) return
    const after = now()
    const expires = result.expires - (s.p.minRemainingMs || 0)
    if (after >= expires) {
      s.drops.stale++
      return
    }
    const active = proof || standing(author, s.ref)
    if (
      (expected && (result.id !== expected.id || !expected.valid())) ||
      (publisher && (!permitted(publisher) || !stillPublishing())) ||
      active?.key !== row.key ||
      active.version !== row.version ||
      !!active.admin !== !!row.admin ||
      active.joined !== row.joined ||
      active.setMs !== row.setMs ||
      (origin && !standing(origin, s.ref)) ||
      ![...handles].some((h) => h.s === s && permitted(h)) ||
      (history &&
        (!request ||
          request !== s.asks.get(origin!) ||
          after >= request.until)) ||
      s.seen.size >= 8192 ||
      (s.rates.size >= 4096 && !s.rates.has(author)) ||
      result.bytes.length > s.p.maxBytes ||
      s.seen.has(result.id) ||
      result.at > time + 2000
    )
      return
    if (!history) {
      // A second local ceiling is independent of author timestamps and the
      // core's burst allowance. Reopening a handle cannot reset this budget.
      const next = s.rates.get(author) ?? 0
      if (
        time < next ||
        !budget(
          s.ingress,
          'channel',
          time,
          1000 / s.p.perSecond,
          Math.min(s.p.perSecond, 8),
        )
      )
        return
      s.rates.set(author, result.rate)
      s.work.observe()
    }
    const e = {
      ...result,
      expires,
      author,
      key: row.key,
      version: row.version,
      // Every caller passes an owned snapshot or a fresh local signature.
      // The judge binds the body as the exact suffix of this line. Cache
      // that view and let the independent verification snapshot be released.
      bytes: line.subarray(line.length - result.bytes.length),
      line,
    }
    return commit(s, e, origin, expected, result.bytes, history)
  }
  // The pull queue hands us an owned record. The app gets an independent
  // snapshot and cannot modify the bytes retained or forwarded by the room host.
  async function acceptApp(
    s: Stream,
    line: Uint8Array,
    origin: string | null,
    expected: Expected | null,
    publisher?: Handle,
    current: () => boolean = () => true,
    ttlMs = s.p.ttl * 1000,
  ) {
    const p = s.p,
      start = now()
    const allowed = () =>
      !stopped &&
      streams.get(s.code) === s &&
      (publisher ? permitted(publisher) && current() : expected?.valid())
    if (s.stamps.size >= 4096 || s.rates.size >= 4096) trim(s, start)
    const ms = 1000 / p.perSecond,
      burst = Math.min(p.perSecond, 8)
    const capacity = () =>
      s.seen.size < 8192 &&
      (s.ingress.get('channel') ?? 0) <= now() + (burst - 1) * ms
    if (!line.length || line.length > p.maxBytes || !allowed() || !capacity())
      return
    if (
      s.pending >= 9 ||
      (!publisher && !budget(s.attempts, 'app', start, ms / 2, 16))
    ) {
      s.drops.busy++
      return
    }
    ++s.pending
    try {
      const digest = await crypto.subtle.digest('SHA-256', join(s.scope, line))
      const id = hex(new Uint8Array(digest, 0, 16))
      if (
        (expected && expected.id !== id) ||
        s.seen.has(id) ||
        !allowed() ||
        !capacity()
      )
        return
      let limited = false
      const available = (identity: string, issuedAt: number) => {
        if (
          typeof identity !== 'string' ||
          !identity.length ||
          identity.length > 128 ||
          !Number.isSafeInteger(issuedAt) ||
          issuedAt < 0 ||
          issuedAt > now() + 2000
        )
          return false
        const last = s.stamps.get(identity)
        if ((s.rates.get(identity) ?? 0) > now()) {
          limited = true
          return false
        }
        return (!last || issuedAt > last.at) && (!!last || s.stamps.size < 4096)
      }
      const body = line.slice()
      const result = await admit?.(body, { ref: s.ref, available, now: start })
      if (!result && limited && publisher) throw Error('Channel rate limit')
      if (!result || !allowed() || s.seen.has(id) || !capacity()) return
      const {
        identity: author,
        issuedAt: at,
        expires: until,
        every = p.every,
      } = result
      const time = now()
      if (
        !available(author, at) ||
        !valid(every, 3600000) ||
        every < p.every ||
        !Number.isSafeInteger(until) ||
        until <= at ||
        until - at > p.ttl * 1000 ||
        (s.rates.size >= 4096 && !s.rates.has(author))
      )
        return
      const expires =
        Math.min(until, publisher ? start + ttlMs : Infinity) -
        (p.minRemainingMs || 0)
      if (expires <= time) {
        s.drops.stale++
        return
      }
      if (!budget(s.ingress, 'channel', time, ms, burst)) return
      // Commit quota and the signed watermark together, after all awaits.
      // A different encoding or subset cannot buy another turn.
      s.rates.set(author, time + every)
      s.stamps.set(author, { at, until: at + p.ttl * 1000 })
      return commit(
        s,
        {
          id,
          author,
          at,
          expires,
          tick: 0,
          bytes: line,
          line,
          local: !!publisher,
        },
        origin,
        expected,
        line.slice(),
      )
    } finally {
      --s.pending
    }
  }
  function commit(
    s: Stream,
    e: RoomEvent,
    origin: string | null,
    expected: Expected | null | undefined,
    payload: Uint8Array,
    history = false,
  ) {
    const { expires } = e
    s.seen.set(e.id, expires)
    s.events.set(e.id, e)
    expireIdle(s, expires)
    if (s.events.size > s.p.keep) {
      let oldest = e
      for (const item of s.events.values())
        if (order(item, oldest) < 0) oldest = item
      discard(s, oldest)
    }
    notify(s, e.id)
    if (openGossip) {
      if (expected) e.binary = expected.binary
      // The host's optional local policy sees only a verified public payload
      // in independent memory. Never expose the retained forwarding buffer.
      if (priority && s.events.has(e.id)) {
        try {
          const rank = priority(payload, e.author, expires)
          if (typeof rank === 'function') e.priority = rank
        } catch {
          /* ordinary delivery remains available */
        }
      }
      s.pull?.learned(e, origin)
      return e.id
    }
    if (!history)
      send(null, join([LIVE], s.scope, u64(e.author), e.line), origin, s.code)
    return e.id
  }
  function request(s: Stream, peer: string) {
    if (openGossip) return s.pull?.sync(peer)
    if (!standing(peer, s.ref) || s.asks.size >= 128 || s.asks.has(peer)) return
    const token = rand(12)
    s.asks.set(peer, { token: hex(token), until: now() + 5000, left: 32 })
    send(peer, join([ASK], s.scope, token), undefined, s.code)
  }
  function receive(peer: string, frame: Uint8Array, route?: string) {
    if (
      stopped ||
      !(frame instanceof Uint8Array) ||
      (!openGossip && frame.length < 45) ||
      frame.length > (openGossip ? MAX_PACKET : 2560)
    )
      return false
    const code = openGossip
      ? (route ?? inventoryScope(frame))
      : hex(frame.subarray(1, 33))
    if (route !== undefined && route !== code) return false
    if (!code) return false
    const s = streams.get(code)
    if (!s) return false
    const time = now()
    if (
      !standing(peer, s.ref) ||
      ![...handles].some((h) => h.s === s && permitted(h))
    )
      return false
    if (!budget(s.attempts, peer, time, 10, 48)) return false
    if (openGossip) return s.pull?.receive(peer, frame) ?? false
    if (frame[0] === ASK) {
      if (frame.length !== 45 || !budget(s.repair, peer, time, 2000, 1))
        return false
      trim(s, time)
      for (const e of ordered(s).slice(-32)) {
        send(
          peer,
          join([HISTORY], s.scope, frame.subarray(33), u64(e.author), e.line),
          undefined,
          s.code,
        )
      }
      return true
    }
    const history = frame[0] === HISTORY
    const request = history ? s.asks.get(peer) : undefined
    if (history) {
      const a = request
      if (
        !a ||
        time >= a.until ||
        a.left <= 0 ||
        frame.length <= 53 ||
        a.token !== hex(frame.subarray(33, 45))
      )
        return false
      a.left--
    } else if (frame[0] !== LIVE) return false
    const off = history ? 45 : 33
    const author = new DataView(frame.buffer, frame.byteOffset)
      .getBigUint64(off, true)
      .toString()
    if (!nonzero(author)) return false
    return insert(
      s,
      time,
      author,
      new Uint8Array(frame.subarray(off + 8)),
      history,
      peer,
      null,
      request,
    ).then(Boolean, () => false)
  }
  function forApp(app: string) {
    return Object.freeze({
      async open(ref: RoomRef, access = 'read') {
        const { room, protocolOwner, protocolName, major } = ref
        if (
          ![room, protocolOwner, protocolName].every(
            (x) =>
              typeof x === 'string' && /^[a-z0-9][a-z0-9.-]{0,31}$/.test(x),
          ) ||
          !valid(major, 65535) ||
          !['read', 'publish'].includes(access)
        )
          throw Error('Invalid channel')
        ref = Object.freeze({ room, protocolOwner, protocolName, major })
        const p = policyFor(policy(ref))
        if (application && p.work)
          throw Error('Application admission cannot use signed-line work')
        const scope = await hash(
          JSON.stringify([
            // The format identifies anchored messages. The local floor,
            // ceiling, demand and neighbor hints never enter the scope.
            ...(openGossip ? ['psibase/inventory/pssz/v1'] : []),
            ...(application
              ? ['chat/channel/open/app/v1']
              : p.work
                ? [openGossip ? 'chat/channel/open/v5' : 'chat/channel/v3']
                : [openGossip ? 'chat/channel/open/v4' : 'chat/channel/v2', 0]),
            chain,
            p.incarnation || '',
            room,
            protocolOwner,
            protocolName,
            major,
            p.revision,
          ]),
        )
        const code = hex(scope)
        let s = streams.get(code)
        if (
          stopped ||
          !grant(app, ref, access) ||
          standing(actor, ref)?.key !== core.key ||
          policy(ref)?.revision !== p.revision ||
          (policy(ref)?.work || 0) !== (p.work || 0) ||
          (policy(ref)?.incarnation || '') !== (p.incarnation || '')
        )
          throw Error('Channel access refused')
        if (!s) {
          for (const [key, old] of streams) {
            trim(old, now())
            if (
              !old.events.size &&
              !old.seen.size &&
              !old.rates.size &&
              ![...handles].some((h) => h.s === old)
            ) {
              old.pull?.close()
              streams.delete(key)
            }
          }
          if (streams.size >= 32) throw Error('Channel limit')
          s = {
            code,
            scope,
            p,
            ref,
            work: workMeter(p.work || 0, p.adaptive, now),
            application,
            stamps: new Map(),
            pending: 0,
            drops: { stale: 0, busy: 0 },
            generation: 0n,
            events: new Map(),
            seen: new Map(),
            rates: new Map(),
            ingress: new Map(),
            attempts: new Map(),
            repair: new Map(),
            asks: new Map(),
          }
          if (openGossip) {
            s.drops.queue = 0
            s.drops.backpressure = 0
            const target = s
            s.pull = pullStream(s, {
              now,
              send,
              allowed: (peer) =>
                !!standing(peer, target.ref) &&
                [...handles].some((h) => h.s === target && permitted(h)),
              async admit({ key, peer, line, binary }, valid) {
                const id = hex(binary.raw!)
                if (application)
                  return acceptApp(target, line, peer, {
                    id,
                    valid,
                    binary,
                  })
                if (!key) return
                const author = await publicId(key)
                if (!nonzero(author) || !valid()) return
                return insert(
                  target,
                  now(),
                  author,
                  line,
                  false,
                  peer,
                  { key: hex(key), version: 1 },
                  null,
                  null,
                  { id, valid, binary },
                )
              },
            })
          }
          streams.set(code, s)
        } else if (
          p.work &&
          (s.p.work !== p.work ||
            s.p.adaptive?.max !== p.adaptive?.max ||
            s.p.adaptive?.target !== p.adaptive?.target)
        ) {
          // Reopening after a host policy change must keep the same scope,
          // dedup history, actor quotas and pending inventory.
          s.p = p
          s.work = workMeter(p.work, p.adaptive, now)
        }
        const listeners = new Set<Listener>()
        const h: Handle = {
          app,
          s,
          access,
          signal(reason, id) {
            for (const f of listeners)
              queueMicrotask(() => {
                if (reason === 'closed') f(reason)
                else if (listeners.has(f) && permitted(h)) f(reason, id)
              })
          },
          close() {
            if (!handles.delete(h)) return
            h.signal('closed')
            listeners.clear()
            if (![...handles].some((x) => x.s === s)) {
              s.asks.clear()
              s.pull?.reset()
            }
          },
        }
        handles.add(h)
        function check() {
          if (!permitted(h)) {
            h.close()
            throw Error('Closed channel')
          }
        }
        return Object.freeze({
          subscribe(f: Listener) {
            check()
            listeners.add(f)
            return () => listeners.delete(f)
          },
          workStatus() {
            check()
            return s.work.stats()
          },
          drops() {
            check()
            return { ...s.drops }
          },
          // Resolve a change notification against the current channel.
          // Recheck access and retention, even after a slow app callback.
          read(id: string) {
            check()
            const e = s.events.get(id)
            if (!e) return
            if (e.expires <= now()) {
              s.drops.stale++
              return
            }
            if (!openGossip) {
              const row = standing(e.author, ref)
              if (!row || row.key !== e.key || row.version !== e.version) return
            }
            return {
              author: e.author,
              ...(application ? { local: e.local } : {}),
              bytes: e.bytes.slice(),
              expires: e.expires,
            }
          },
          async snapshot() {
            check()
            trim(s, now())
            return {
              generation: s.generation,
              mayPublish: access === 'publish',
              work: p.work ? 'required' : 'disabled',
              policy: {
                revision: BigInt(p.revision),
                maxBytes: p.maxBytes,
                effort: s.work.bits(),
                retentionMs: p.ttl * 1000,
                maxRetainedEvents: p.keep,
                channelEventsPerSecond: p.perSecond,
                memberEventsPerSecond: 1000 / p.every,
              },
              events: ordered(s).map(
                ({ id, author, at, tick, expires, bytes }) => ({
                  id,
                  author,
                  logicalClock: BigInt(at) * 65536n + BigInt(tick),
                  expiresAtMs: expires,
                  bytes: bytes.slice(),
                }),
              ),
            }
          },
          async prepareWork(on: boolean) {
            check()
            if (on && !p.work) throw Error('Work is disabled')
            if (on && !(await s.p.start?.())) throw Error('No work anchor')
          },
          async publish(
            body: Uint8Array,
            ttlMs = p.ttl * 1000,
            current: () => boolean = () => true,
          ) {
            check()
            if (
              access !== 'publish' ||
              !(body instanceof Uint8Array) ||
              body.length === 0 ||
              body.length > p.maxBytes ||
              !valid(ttlMs, p.ttl * 1000) ||
              ttlMs % 1000
            )
              throw Error('Publish refused')
            const time = now()
            trim(s, time)
            if (application) {
              const id = await acceptApp(
                s,
                new Uint8Array(body),
                null,
                null,
                h,
                current,
                ttlMs,
              )
              if (!id) throw Error('Application declined publication')
              return id
            }
            if ((s.rates.get(actor) || 0) > time)
              throw Error('Channel rate limit')
            const entries = ordered(s),
              last = entries.at(-1)
            const at = Math.max(time, last?.at || 0),
              tick = at === last?.at ? last.tick + 1 : 0
            const named = new Set(entries.flatMap((e) => e.parents ?? []))
            const parents = entries
              .filter((e) => !named.has(e.id))
              .slice(-2)
              .map((e) => e.id)
              .sort()
            let mining: Policy | null = p
            if (p.work) {
              body = new Uint8Array(body)
              mining = await policyAt(
                s.p,
                s.pull?.publishBits() ?? s.work.bits(),
              )
              check()
              if (!mining) throw Error('No work anchor')
            }
            const fresh = () => {
              check()
              if (!current()) throw Error('Publication cancelled')
              if (now() + (p.minRemainingMs || 0) >= at + ttlMs)
                throw Error('Publication expired')
            }
            fresh()
            if (!('sign' in core)) throw Error('Missing signing identity')
            const line = await core.sign(
              scope,
              actor,
              standing(actor, ref)!.version,
              at,
              tick,
              ttlMs / 1000,
              parents,
              body,
              mining,
              fresh,
            )
            fresh()
            const id =
              line &&
              (await insert(
                s,
                now(),
                actor,
                line,
                false,
                null,
                null,
                null,
                h,
                undefined,
                current,
              ))
            if (!id) throw Error('Channel rejected publication')
            return id
          },
          close: h.close,
        })
      },
    })
  }
  return Object.freeze({
    key: core.key,
    forApp,
    receive,
    sweep,
    routes(peer: string) {
      // Called once per recipient on every send. Check permission and membership
      // here without rescanning the entire message history for every peer.
      const codes = new Set<string>()
      for (const h of handles)
        if (permitted(h) && standing(peer, h.s.ref)) codes.add(h.s.code)
      return [...codes]
    },
    flow(peer: string, scope: string, ready: boolean) {
      streams.get(scope)?.pull?.flow(peer, ready)
    },
    disconnect(peer: string, scope?: string) {
      for (const s of streams.values())
        if (!scope || scope === s.code) s.pull?.detach(peer)
    },
    sync(peer: string, scope?: string) {
      sweep()
      for (const s of streams.values())
        if ((!scope || s.code === scope) && [...handles].some((h) => h.s === s))
          request(s, peer)
    },
    close() {
      stopped = true
      for (const h of handles) h.close()
      for (const s of streams.values()) {
        s.pull?.close()
        clearTimeout(s.cleanup)
        for (const e of s.events.values()) discard(s, e)
        s.seen.clear()
      }
      streams.clear()
    },
  })
}
