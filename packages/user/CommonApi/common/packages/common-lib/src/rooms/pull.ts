// Batched pull for public binary channels. Short IDs are routing hints only.
// All admission, rate limits and full IDs remain with the ordinary room judge.
import {
  compact,
  encodeInventory,
  MAX_IDS,
  short,
  unpack,
} from './inventory.ts'
export { MAX_PACKET, pack, unpack } from './inventory.ts'

import type { RoomScore } from '../rooms.ts'
import type { InventoryId } from './inventory.ts'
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
  hint?: bigint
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
interface Link extends WorkHint {
  sent: Map<InventoryId, string>
  theirs: Map<InventoryId, boolean>
  offers: Events
  replies: Events
  wants: InventoryId[]
  full: boolean
  blocked?: boolean
}
interface Pending {
  sources: Map<string, InventoryId>
  peer?: string
  requested?: InventoryId
  received?: boolean
  last: number
  until: number
}
interface Ticket {
  peer: string
  token: bigint
  id: string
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

const ranked = (a: RoomEvent, b: RoomEvent) =>
  (a.rank ?? 0) > (b.rank ?? 0)
    ? -1
    : (a.rank ?? 0) < (b.rank ?? 0)
      ? 1
      : recent(a, b)
const recent = (a: RoomEvent, b: RoomEvent) =>
  b.at - a.at || b.tick - a.tick || b.id.localeCompare(a.id)
const limit = <K, V>(map: Map<K, V>, n: number) => {
  while (map.size > n) map.delete(map.keys().next().value!)
}

export function pullStream(
  s: QueueState,
  { now, send, allowed, admit }: Options,
) {
  const links = new Map<string, Link>(),
    known = new Map<bigint, string | null>(),
    missing = new Map<bigint, Pending>(),
    inbox = new Map<bigint, Ticket>()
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
    !!e && e.expires > t && s.events.get(e.id) === e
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
  function queue(map: Events, e: RoomEvent) {
    map.set(e.id, e)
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
      if (worst) map.delete(worst.id)
      ++s.drops.queue
    }
  }
  function learned(e: RoomEvent, origin?: string | null) {
    if (!origin) activity()
    const h = e.hint ?? short(e.id)
    e.hint = h
    if (!known.has(h)) known.set(h, e.id)
    else if (known.get(h) !== e.id) known.set(h, null)
    missing.delete(h)
    for (const [peer, l] of links) {
      if (
        peer !== origin &&
        (!l.theirs.has(h) || known.get(h) === null) &&
        !l.theirs.has(e.id)
      )
        queue(l.offers, e)
    }
    if (links.size) {
      repairAt = Math.min(repairAt, now() + 4200)
      wake()
    }
  }
  function forget(id: string) {
    const h = short(id)
    if (known.get(h) === id) known.delete(h)
    else if (known.get(h) === null) {
      const matches = [...s.seen.keys()].filter((k) => short(k) === h)
      if (!matches.length) known.delete(h)
      else if (matches.length === 1) known.set(h, matches[0])
    }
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
        sent: new Map(),
        theirs: new Map(),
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
  function have(id: InventoryId) {
    return compact(id) ? known.has(id) : s.seen.has(id)
  }
  function note(peer: string, l: Link, id: InventoryId) {
    const h = short(id)
    l.theirs.set(id, true)
    limit(l.theirs, 256)
    const full = compact(id) ? known.get(id) : id
    if (full) l.offers.delete(full)
    if (have(id)) return
    // Merge simultaneous ads across neighbors. Only one may supply a line.
    if (!missing.has(h)) {
      if (missing.size >= 256) {
        ++s.drops.queue
        return
      }
      activity()
      missing.set(h, { sources: new Map(), last: now(), until: 0 })
    }
    const m = missing.get(h)!
    if (m.peer !== peer) m.sources.set(peer, id)
    m.last = now()
  }
  function valid(ticket: Ticket) {
    return (
      !closed &&
      missing.get(ticket.token) === ticket.m &&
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
      const [id, x] = inbox.entries().next().value!
      inbox.delete(id)
      if (!valid(x) || s.seen.has(x.id)) continue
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
  function receive(peer: string, frame: Uint8Array) {
    const l = links.get(peer)
    if (!l) return false
    const packet = unpack(frame, !!s.p.work, s.application)
    if (!packet || !packet.scope.every((b, i) => b === s.scope[i])) return false
    if (s.p.work) {
      l.work = packet.effort
      l.workUntil = now() + 3000
    }
    // Preserve the supplier’s advertised order within a fresh inventory.
    for (const id of packet.offers.reverse()) note(peer, l, id)
    for (const id of packet.wants) {
      const full = l.sent.get(id)
      const e = full ? s.events.get(full) : undefined
      if (!live(e, now())) continue
      l.sent.delete(id)
      queue(l.replies, e)
    }
    for (const r of packet.replies) {
      const id = r.hint
      const m = missing.get(id)
      if (
        !m ||
        m.peer !== peer ||
        (m.requested !== id && m.requested !== r.id) ||
        m.received ||
        m.until <= now() ||
        s.seen.has(r.id)
      )
        continue
      if (inbox.size >= 64) {
        ++s.drops.queue
        continue
      }
      m.received = true
      // Only a selected reply survives receive(). Isolate it before any
      // await, without retaining a whole packet or aliasing caller memory.
      inbox.set(id, {
        id: r.id,
        key: r.key ? new Uint8Array(r.key) : undefined,
        line: new Uint8Array(r.line),
        token: id,
        m,
        peer,
      })
    }
    if (inbox.size) pump()
    if (missing.size || l.replies.size) wake()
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
    for (const l of links.values()) l.wants = []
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
          for (const e of s.events.values())
            if (live(e, t)) {
              score(e, t)
              full.push(e)
            }
          full.sort(ranked)
          full.length = Math.min(full.length, MAX_IDS)
        }
        for (const e of full) {
          if (!l.offers.has(e.id) && !l.theirs.has(e.id)) candidates.push(e)
        }
      }
      const offers = candidates.sort(ranked).slice(0, MAX_IDS)
      l.full = false
      const replies = [...l.replies.values()].sort(ranked)
      if (!offers.length && !replies.length && !l.wants.length) continue
      const hints = offers.map((e) =>
        exact || known.get(e.hint!) === null ? e.id : (e.hint ?? short(e.id)),
      )
      const { frame, count: sentReplies } = encodeInventory(
        s.scope,
        hints,
        l.wants,
        replies,
        s.p.work ? s.work.bits() : 1,
        s.application,
      )
      const sent = send(peer, frame, undefined, s.code)
      for (const id of l.wants) {
        const m = missing.get(short(id))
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
        l.offers.delete(offers[i].id)
        l.sent.set(hints[i], offers[i].id)
      }
      limit(l.sent, 256)
      for (let i = 0; i < sentReplies; i++) l.replies.delete(replies[i].id)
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
  }
  const publishBits = () => s.work.publish(links.values())
  return {
    publishBits,
    learned,
    forget,
    sync,
    flow,
    detach,
    receive,
    close,
    reset,
  }
}
