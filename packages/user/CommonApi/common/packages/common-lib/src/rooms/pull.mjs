// Batched pull for public binary channels. Short IDs are routing hints only.
// All admission, rate limits and full IDs remain with the ordinary room judge.
import { bytes, hex } from './codec.mjs'
export const BATCH = 5,
  MAX_PACKET = 12288
const HEADER = 38,
  MAX_IDS = 32,
  MAX_LINES = 16
// Big-endian integers preserve the exact eight wire bytes, including zero.
// Only full IDs cross the authenticated event API as hex strings.
const compact = (id) => typeof id === 'bigint'
const short = (id) => (compact(id) ? id : BigInt('0x' + id.slice(0, 16)))
const view = (a) => new DataView(a.buffer, a.byteOffset, a.byteLength)
const ranked = (a, b) =>
  a.rank > b.rank ? -1 : a.rank < b.rank ? 1 : recent(a, b)
const recent = (a, b) =>
  b.at - a.at || b.tick - a.tick || b.id.localeCompare(a.id)
const limit = (map, n) => {
  while (map.size > n) map.delete(map.keys().next().value)
}

// kind, scope[32], four u8 counts (offers and requests, short then full),
// one u8 line count, IDs, then (u16le line length, full ID, key, line)*.
export function pack(
  scope,
  offers,
  wants,
  replies,
  effort = 1,
  application = false,
) {
  // Application-verified bodies carry only the ID. The scope selects
  // the record format, never a flag supplied by the sending neighbor.
  const prefix = application ? 16 : 49
  const lists = [[], [], [], []]
  for (const id of offers) lists[compact(id) ? 0 : 1].push(id)
  for (const id of wants) lists[compact(id) ? 2 : 3].push(id)
  let size = HEADER
  for (let k = 0; k < 4; ++k) size += lists[k].length * (k % 2 ? 16 : 8)
  let n = 0
  for (const e of replies) {
    if (n === MAX_LINES || size + 2 + prefix + e.line.length > MAX_PACKET) break
    size += 2 + prefix + e.line.length
    ++n
  }
  const frame = new Uint8Array(size)
  const data = view(frame)
  frame[0] = BATCH
  frame.set(scope, 1)
  // Anchored v5 uses the three spare bits for a bounded, advisory floor.
  frame[37] = n | ((effort - 1) << 5)
  let offset = HEADER
  for (const [i, list] of lists.entries()) {
    frame[33 + i] = list.length
    for (const id of list) {
      if (compact(id)) data.setBigUint64(offset, id)
      else frame.set(bytes(id), offset)
      offset += i % 2 ? 16 : 8
    }
  }
  for (let i = 0; i < n; i++) {
    const e = replies[i],
      len = e.line.length
    frame[offset++] = len
    frame[offset++] = len >> 8
    if (e.record) frame.set(e.record, offset)
    else {
      frame.set(bytes(e.id), offset)
      if (!application) frame.set(bytes(e.key), offset + 16)
      frame.set(e.line, offset + prefix)
    }
    offset += prefix + len
  }
  return frame
}
export function unpack(frame, anchored = false, application = false) {
  const prefix = application ? 16 : 49
  const count = anchored ? frame[37] & 31 : frame[37]
  if (
    frame.length < HEADER ||
    frame.length > MAX_PACKET ||
    frame[0] !== BATCH ||
    frame[33] + frame[34] > MAX_IDS ||
    frame[35] + frame[36] > MAX_IDS ||
    count > MAX_LINES ||
    frame.length === HEADER
  )
    return
  const data = view(frame)
  const offers = [],
    wants = [],
    replies = []
  let offset = HEADER
  for (let k = 0; k < 4; k++) {
    const n = k % 2 ? 16 : 8
    if (offset + n * frame[33 + k] > frame.length) return
    for (let i = 0; i < frame[33 + k]; i++) {
      const list = k < 2 ? offers : wants
      list.push(
        n === 8
          ? data.getBigUint64(offset)
          : hex(frame.subarray(offset, offset + n)),
      )
      offset += n
    }
  }
  for (let i = 0; i < count; i++) {
    const len = frame[offset] | (frame[offset + 1] << 8)
    offset += 2
    if (
      len < (application ? 1 : 6) ||
      len > 2500 ||
      offset + prefix + len > frame.length ||
      (!application && ![2, 3].includes(frame[offset + 16]))
    )
      return
    replies.push({
      hint: data.getBigUint64(offset),
      id: hex(frame.subarray(offset, offset + 16)),
      record: frame.subarray(offset, offset + prefix + len),
    })
    offset += prefix + len
  }
  if (offset === frame.length) return { offers, wants, replies }
}

export function pullStream(s, { now, send, allowed, admit }) {
  const links = new Map(),
    known = new Map(),
    missing = new Map(),
    inbox = new Map()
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
  let timer,
    due = Infinity,
    pumpTimer,
    last = -Infinity,
    repairAt = Infinity,
    closed = false
  const live = (e, t) => e && e.expires > t && s.events.get(e.id) === e
  function wake(at = now()) {
    if (closed || !links.size) return
    const target = Math.max(last + (now() < batchUntil ? 145 : 8), at + 5)
    if (target >= due) return
    clearTimeout(timer)
    due = target
    timer = setTimeout(flush, Math.max(0, target - now()))
    timer.unref?.()
  }
  // Re-evaluate a local preference once per decision, never per comparison.
  // A bad score must not disrupt delivery or change the validity of a line.
  let round = 0
  function score(e, t) {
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
  function queue(map, e) {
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
      map.delete(worst.id)
      ++s.drops.queue
    }
  }
  function learned(e, origin) {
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
  function forget(id) {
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
  function sync(peer) {
    if (!allowed(peer) || (!links.has(peer) && links.size >= 16)) return
    if (!links.has(peer))
      links.set(peer, {
        offers: new Map(),
        replies: new Map(),
        sent: new Map(),
        theirs: new Map(),
        full: true,
      })
    links.get(peer).full = s.events.size > 0
    if (s.events.size) wake()
  }
  function flow(peer, ready) {
    const link = links.get(peer)
    if (!link || !!link.blocked === !ready) return
    link.blocked = !ready
    if (ready) wake()
  }
  function detach(peer) {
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
  function have(id) {
    return compact(id) ? known.has(id) : s.seen.has(id)
  }
  function note(peer, l, id) {
    const h = short(id)
    l.theirs.set(id, true)
    limit(l.theirs, 256)
    l.offers.delete(compact(id) ? known.get(id) : id)
    if (have(id)) return
    // Merge simultaneous ads across neighbors. Only one may supply a line.
    if (!missing.has(h)) {
      if (missing.size >= 256) {
        ++s.drops.queue
        return
      }
      activity()
      missing.set(h, { sources: new Map() })
    }
    const m = missing.get(h)
    if (m.peer !== peer) m.sources.set(peer, id)
    m.last = now()
  }
  function valid(ticket) {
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
        pumpTimer.unref?.()
        return
      }
      const [id, x] = inbox.entries().next().value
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
  function receive(peer, frame) {
    const l = links.get(peer)
    if (!l) return false
    const packet = unpack(frame, !!s.p.work, s.application)
    if (!packet) return false
    if (s.p.work) {
      l.work = (frame[37] >> 5) + 1
      l.workUntil = now() + 3000
    }
    // Preserve the supplier’s advertised order within a fresh inventory.
    for (const id of packet.offers.reverse()) note(peer, l, id)
    for (const id of packet.wants) {
      const full = l.sent.get(id)
      const e = s.events.get(full)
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
      const record = new Uint8Array(r.record)
      inbox.set(id, {
        id: r.id,
        record,
        key: s.application ? undefined : record.subarray(16, 49),
        line: record.subarray(s.application ? 16 : 49),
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
    let full,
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
      const m = missing.get(id)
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
        exact || known.get(e.hint) === null ? e.id : e.hint,
      )
      const frame = pack(
        s.scope,
        hints,
        l.wants,
        replies,
        s.p.work ? s.work.bits() : 1,
        s.application,
      )
      const sent = send(peer, frame)
      for (const id of l.wants) {
        const m = missing.get(short(id))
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
      for (let i = 0; i < (frame[37] & 31); i++) l.replies.delete(replies[i].id)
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
