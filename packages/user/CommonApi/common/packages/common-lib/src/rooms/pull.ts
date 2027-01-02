// Batched pull for public binary channels. Short IDs are routing hints only.
// All admission, rate limits and full IDs remain with the ordinary room judge.
import {
  inventory,
  encodeInventory,
  MAX_IDS,
  MAX_PACKET,
  validInventory,
} from './inventory.ts'
import { BinaryId, IdMap, Probe, same } from './inventory-id.ts'
import { bytes } from './codec.ts'
import type { PsszCursor } from '../../../../../../../../external/psio/js/src/pssz.ts'
export { MAX_PACKET, pack, unpack } from './inventory.ts'

import type { RoomScore } from '../rooms.ts'
import type { Policy, WorkHint, workMeter } from './work.ts'
import type { carrier } from './webrtc.ts'

export interface RoomEvent {
  id: string
  author: string
  line: Uint8Array
  bytes: Uint8Array
  at: number
  expires: number
  tick: number
  binary?: BinaryId
  key?: string
  version?: number
  parents?: string[]
  local?: boolean
  priority?: RoomScore
  round?: number
  rank?: number | bigint
}
type Events = Map<string, RoomEvent>
interface QueueState {
  scope: Uint8Array
  code: string
  p: Policy
  work: ReturnType<typeof workMeter>
  events: Events
  seen: Map<string, number>
  ingress: Map<string, number>
  pending: number
  application: boolean
  drops: Record<string, number>
}
type Queue = Map<BinaryId, RoomEvent>
interface Link extends WorkHint {
  sent: IdMap<BinaryId>
  theirs: IdMap<true>
  offers: Queue
  replies: Queue
  wants: BinaryId[]
  full: boolean
  blocked?: boolean
}
interface Pending {
  sources: Map<string, BinaryId>
  peer?: string
  requested?: BinaryId
  received?: boolean
  last: number
  until: number
}
interface Ticket {
  peer: string
  binary: BinaryId
  key?: Uint8Array<ArrayBuffer>
  line: Uint8Array<ArrayBuffer>
  m: Pending
}
interface Options {
  now(): number
  send: ReturnType<typeof carrier>['send']
  allowed(peer: string): boolean
  admit(ticket: Ticket, valid: () => boolean): Promise<string | undefined>
}

const replyId = (e: RoomEvent) => e.binary!.raw!
const ranked = (a: RoomEvent, b: RoomEvent) =>
  (a.rank ?? 0) > (b.rank ?? 0)
    ? -1
    : (a.rank ?? 0) < (b.rank ?? 0)
      ? 1
      : recent(a, b)
const recent = (a: RoomEvent, b: RoomEvent) =>
  b.at - a.at || b.tick - a.tick || b.id.localeCompare(a.id)
export function pullStream(
  s: QueueState,
  { now, send, allowed, admit }: Options,
) {
  const links = new Map<string, Link>(),
    known = new IdMap<BinaryId[]>(),
    retained = new Map<BinaryId, RoomEvent>(),
    names = new Map<string, BinaryId>(),
    missing = new IdMap<Pending>(),
    inbox = new IdMap<Ticket>()
  const reader = inventory.validatedReader({ rejectUnknown: true })
  const probe = new Probe()
  // Interactive traffic can turn around immediately. Under sustained
  // traffic, one frame per direction can carry all three phases together.
  let active = 0,
    count = 0,
    windowStart = -Infinity,
    batchUntil = -Infinity
  function activity() {
    const t = now()
    if (t - windowStart >= 250) {
      windowStart = t
      count = 0
    }
    if (++count >= 5) batchUntil = t + 800
  }
  let timer: ReturnType<typeof setTimeout> | undefined,
    due = Infinity,
    pumpTimer: ReturnType<typeof setTimeout> | undefined,
    last = -Infinity,
    repairAt = Infinity,
    closed = false
  const live = (e: RoomEvent | undefined, t: number): e is RoomEvent =>
    !!e && e.expires > t && retained.get(e.binary!) === e
  function wake(at = now()) {
    if (closed || !links.size) return
    const target = Math.max(last + (now() < batchUntil ? 145 : 8), at + 5)
    if (target >= due) return
    clearTimeout(timer)
    due = target
    timer = setTimeout(flush, Math.max(0, target - now()))
    ;(timer as { unref?(): void }).unref?.()
  }
  // Re-evaluate a local preference once per decision, never per comparison.
  // A bad score must not disrupt delivery or change the validity of a line.
  let round = 0
  function score(e: RoomEvent, t: number) {
    if (e.round === round) return
    e.round = round
    e.rank = 0
    try {
      const n = e.priority?.(t)
      if (typeof n === 'bigint' || Number.isFinite(n)) e.rank = n
    } catch {
      /* default to recency */
    }
  }
  function queue(map: Queue, e: RoomEvent) {
    map.set(e.binary!, e)
    if (map.size > 64) {
      const t = now()
      ++round
      let worst
      for (const item of map.values()) {
        if (!live(item, t)) {
          worst = item
          break
        }
        score(item, t)
        if (!worst || ranked(item, worst) > 0) worst = item
      }
      if (worst) map.delete(worst.binary!)
      ++s.drops.queue
    }
  }
  function learned(e: RoomEvent, origin?: string | null) {
    if (!origin) activity()
    // The host exposes hex IDs to applications. Cross that boundary once,
    // using the already verified binary ID on every inbound line.
    const id = (e.binary ??= BinaryId.full(bytes(e.id)))
    const h = id.prefix
    const group = known.get(h)
    if (group) group.push(id)
    else known.set(h, [id])
    names.set(e.id, id)
    if (s.events.get(e.id) === e) retained.set(id, e)
    missing.delete(h)
    for (const [peer, l] of links) {
      if (peer !== origin && (group || !l.theirs.find(h)) && !l.theirs.find(id))
        queue(l.offers, e)
    }
    if (links.size) {
      repairAt = Math.min(repairAt, now() + 4200)
      wake()
    }
  }
  // A capacity eviction releases the body, but its ID still suppresses
  // duplicates until the host expires the seen record.
  function discard(e: RoomEvent) {
    if (e.binary) retained.delete(e.binary)
  }
  function forget(name: string) {
    const id = names.get(name)
    if (!id) return
    names.delete(name)
    retained.delete(id)
    const h = id.prefix
    const group = known.get(h)!
    group.splice(group.indexOf(id), 1)
    if (!group.length) known.delete(h)
    for (const l of links.values()) {
      l.offers.delete(id)
      l.replies.delete(id)
      l.sent.delete(id)
      l.theirs.delete(id)
      if (l.sent.get(h) === id) l.sent.delete(h)
      l.theirs.delete(h)
    }
  }
  function sync(peer: string) {
    if (!allowed(peer) || (!links.has(peer) && links.size >= 16)) return
    if (!links.has(peer))
      links.set(peer, {
        offers: new Map(),
        replies: new Map(),
        sent: new IdMap(),
        theirs: new IdMap(),
        full: true,
        wants: [],
        work: 0,
        workUntil: 0,
      })
    links.get(peer)!.full = s.events.size > 0
    if (s.events.size) wake()
  }
  function flow(peer: string, ready: boolean) {
    const link = links.get(peer)
    if (!link || !!link.blocked === !ready) return
    link.blocked = !ready
    if (ready) wake()
  }
  function detach(peer: string) {
    links.delete(peer)
    for (const [id, m] of missing) {
      m.sources.delete(peer)
      if (m.peer === peer) {
        m.peer = undefined
        m.received = false
        inbox.delete(id)
      }
      if (!m.peer && !m.sources.size) missing.delete(id)
    }
    if (!links.size) {
      clearTimeout(timer)
      due = repairAt = Infinity
    } else if (missing.size) wake()
  }
  function match(group: BinaryId[] | undefined, key: Probe | BinaryId) {
    if (!group) return
    if (!key.exact) return group.length === 1 ? group[0] : undefined
    for (let i = 0; i < group.length; ++i)
      if (same(group[i], key)) return group[i]
    return
  }
  function note(peer: string, l: Link, value: PsszCursor, exact: boolean) {
    const key = probe.read(value, exact)
    const group = known.get(key.prefix)
    const full = match(group, key)
    const seen = l.theirs.find(key)
    const id = seen ?? (exact ? full : group?.[0].prefix) ?? key.retain(value)
    if (!seen) {
      l.theirs.set(id, true)
      l.theirs.trim(256)
    }
    if (full) l.offers.delete(full)
    if (full || (!exact && group)) return
    // Merge simultaneous ads across neighbors. Only one may supply a line.
    let m = missing.get(id.prefix)
    if (!m) {
      if (missing.size >= 256) {
        ++s.drops.queue
        return
      }
      activity()
      m = { sources: new Map(), last: now(), until: 0 }
      missing.set(id.prefix, m)
    }
    if (m.peer !== peer) m.sources.set(peer, id)
    m.last = now()
  }
  function valid(ticket: Ticket) {
    return (
      !closed &&
      missing.get(ticket.binary.prefix) === ticket.m &&
      ticket.m.peer === ticket.peer &&
      allowed(ticket.peer)
    )
  }
  function pump() {
    if (pumpTimer || closed) return
    // Leave the eighth burst slot for the local publisher. Real incoming
    // lines must pass the same live limits as any local publication.
    const step = 1000 / s.p.perSecond,
      burst = Math.min(s.p.perSecond, 7)
    while (inbox.size && active < 8) {
      const t = now()
      // Reserve capacity for checks that have not committed yet, without
      // charging an author or the channel for unauthenticated input.
      const wait =
        Math.max(t, s.ingress.get('channel') || 0) +
        Math.max(s.pending, active) * step -
        t -
        (burst - 1) * step
      if (wait > 0) {
        pumpTimer = setTimeout(
          () => {
            pumpTimer = undefined
            pump()
          },
          Math.ceil(wait) + Math.min(25, (burst - 1) * step),
        )
        ;(pumpTimer as { unref?(): void }).unref?.()
        return
      }
      const id = inbox.first()
      const x = inbox.get(id)!
      inbox.delete(id)
      if (!valid(x) || match(known.get(id), x.binary)) continue
      // publicId() is asynchronous too. Count it before starting a batch.
      ++active
      admit(x, () => valid(x))
        .catch(() => false)
        .finally(() => {
          --active
          if (valid(x)) {
            x.m.peer = undefined
            x.m.received = false
            if (!x.m.sources.size) missing.delete(id)
            if (missing.size) wake()
          }
          pump()
        })
    }
  }
  function requests(l: Link, ids: PsszCursor, exact: boolean) {
    for (let i = 0; i < ids.length; ++i) {
      const id = probe.read(ids.at(i), exact)
      const full = l.sent.get(id)
      const e = full && retained.get(full)
      if (!live(e, now())) continue
      l.sent.delete(id)
      queue(l.replies, e)
    }
  }
  // The reader and visitor are synchronous. Neither cursors nor the probe
  // escape this call. Start asynchronous admission only after read returns.
  let sender = ''
  function visit(packet: PsszCursor) {
    const peer = sender
    const l = links.get(peer)!
    if (
      !packet.get('scope').equals(s.scope) ||
      !validInventory(packet, !!s.p.work, s.application)
    )
      return false
    if (s.p.work) {
      l.work = packet.get('effort').byte(0)
      l.workUntil = now() + 3000
    }
    // Preserve the supplier's order in the reverse-priority request queue.
    const exact = packet.get('exact_offers')
    const offers = packet.get('offers')
    for (let i = exact.length - 1; i >= 0; --i) note(peer, l, exact.at(i), true)
    for (let i = offers.length - 1; i >= 0; --i)
      note(peer, l, offers.at(i), false)
    requests(l, packet.get('wants'), false)
    requests(l, packet.get('exact_wants'), true)
    const replies = packet.get('replies')
    for (let i = 0; i < replies.length; ++i) {
      const r = replies.at(i)
      const raw = r.get('id')
      const id = probe.read(raw, true)
      const m = missing.get(id.prefix)
      if (
        !m ||
        m.peer !== peer ||
        !m.requested ||
        (m.requested.exact && !same(m.requested, id)) ||
        m.received ||
        m.until <= now() ||
        match(known.get(id.prefix), id)
      )
        continue
      if (inbox.size >= 64) {
        ++s.drops.queue
        continue
      }
      m.received = true
      const binary = m.requested.exact ? m.requested : id.retain(raw)
      const key = r.get('key').optional()
      inbox.set(binary.prefix, {
        binary,
        key: key ? new Uint8Array(key.bytes()) : undefined,
        line: new Uint8Array(r.get('line').bytes()),
        m,
        peer,
      })
    }
    return true
  }
  function receive(peer: string, frame: Uint8Array) {
    if (
      !links.has(peer) ||
      !(frame instanceof Uint8Array) ||
      frame.length > MAX_PACKET
    )
      return false
    sender = peer
    try {
      if (!reader.read(frame, visit)) return false
    } catch {
      return false
    } finally {
      sender = ''
    }
    if (inbox.size) pump()
    if (missing.size || links.get(peer)?.replies.size) wake()
    return true
  }
  function flush() {
    clearTimeout(timer)
    due = Infinity
    if (closed) return
    const t = now()
    last = t
    ++round
    for (const peer of links.keys()) if (!allowed(peer)) detach(peer)
    if (!links.size) return
    const repair = t >= repairAt
    if (repair) repairAt = Infinity
    let full: RoomEvent[] | undefined,
      again = false,
      next = repairAt
    for (const l of links.values()) l.wants.length = 0
    let credit = 56
    // Bound requests independently of the outbound transport window. A
    // missing hint occupies a credit until verified, failed or timed out.
    const ready = []
    for (const [id, m] of missing) {
      if (m.received) {
        --credit
        continue
      }
      if (m.peer && t < m.until) {
        next = Math.min(next, m.until)
        --credit
        continue
      }
      m.peer = undefined
      if (!m.sources.size || t >= m.last + 6000) {
        missing.delete(id)
        continue
      }
      next = Math.min(next, m.last + 6000)
      ready.push(id)
    }
    // Local observation order is all we know until the line verifies.
    for (const id of ready.reverse()) {
      if (credit <= 0) break
      const m = missing.get(id)!
      for (const [source, hint] of m.sources) {
        const l = links.get(source)
        if (!l) {
          m.sources.delete(source)
          continue
        }
        if (l.blocked) continue
        if (l.wants.length < MAX_IDS) {
          l.wants.push(hint)
          m.requested = hint
          --credit
          m.peer = source
          break
        }
      }
      if (!m.peer) {
        if (!m.sources.size) missing.delete(id)
        else if ([...m.sources.keys()].some((k) => !links.get(k)?.blocked))
          again = true
      }
    }
    for (const [peer, l] of links) {
      if (l.blocked) continue
      for (const q of [l.offers, l.replies])
        for (const [id, e] of q) {
          if (!live(e, t)) q.delete(id)
          else score(e, t)
        }
      const candidates = [...l.offers.values()]
      const exact = l.full || repair
      if (exact) {
        if (!full) {
          full = []
          for (const e of retained.values())
            if (live(e, t)) {
              score(e, t)
              full.push(e)
            }
          full.sort(ranked)
          full.length = Math.min(full.length, MAX_IDS)
        }
        for (const e of full) {
          if (!l.offers.has(e.binary!) && !l.theirs.find(e.binary!))
            candidates.push(e)
        }
      }
      const offers = candidates.sort(ranked).slice(0, MAX_IDS)
      l.full = false
      const replies = [...l.replies.values()].sort(ranked)
      if (!offers.length && !replies.length && !l.wants.length) continue
      const hints = offers.map((e) => {
        const id = e.binary!
        return exact || known.get(id.prefix)!.length > 1 ? id : id.prefix
      })
      const { frame, count: sentReplies } = encodeInventory(
        s.scope,
        hints,
        l.wants,
        replies,
        s.p.work ? s.work.bits() : 1,
        s.application,
        replyId,
      )
      const sent = send(peer, frame, undefined, s.code)
      for (const id of l.wants) {
        const m = missing.get(id.prefix)
        if (!m) continue
        if (!sent) {
          m.peer = undefined
          continue
        }
        m.sources.delete(peer)
        m.until = t + 2600
        next = Math.min(next, m.until)
      }
      if (!sent) {
        ++s.drops.backpressure
        l.full = exact
        if (!l.blocked || l.wants.length) again = true
        continue
      }
      for (let i = 0; i < offers.length; i++) {
        l.offers.delete(offers[i].binary!)
        l.sent.set(hints[i], offers[i].binary!)
      }
      l.sent.trim(256)
      for (let i = 0; i < sentReplies; i++) l.replies.delete(replies[i].binary!)
      if (l.offers.size || l.replies.size) again = true
    }
    if (again) wake()
    else if (next < Infinity) wake(next)
  }
  function reset() {
    last = batchUntil = windowStart = -Infinity
    due = repairAt = Infinity
    clearTimeout(timer)
    clearTimeout(pumpTimer)
    links.clear()
    missing.clear()
    inbox.clear()
    pumpTimer = undefined
  }
  function close() {
    closed = true
    reset()
    known.clear()
    names.clear()
    retained.clear()
  }
  const publishBits = () => s.work.publish(links.values())
  return {
    publishBits,
    learned,
    discard,
    forget,
    sync,
    flow,
    detach,
    receive,
    close,
    reset,
  }
}
