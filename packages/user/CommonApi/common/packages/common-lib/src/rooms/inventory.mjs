// Public room inventory. Rust owns the schema and byte vectors in XRooms/tests/inventory.rs.
import { PsszSchema } from '../../../../../../../../external/psio/js/src/pssz.ts'
import { inventorySchema } from './inventory-schema.mjs'
import { bytes, hex } from './codec.mjs'

export const inventory = PsszSchema.decode(inventorySchema).type('Inventory')
export const MAX_PACKET = 12288,
  MAX_IDS = 32
const MAX_LINES = 16
export const compact = (id) => typeof id === 'bigint'
export const short = (id) => (compact(id) ? id : BigInt('0x' + id.slice(0, 16)))

function split(ids) {
  const hints = [],
    exact = []
  for (const id of ids) {
    if (compact(id)) hints.push(id)
    else exact.push(bytes(id))
  }
  return [hints, exact]
}

export function encodeInventory(
  scope,
  advertised,
  requested,
  entries,
  effort = 1,
  application = false,
) {
  const [offers, exact_offers] = split(advertised)
  const [wants, exact_wants] = split(requested)
  const replies = entries.slice(0, MAX_LINES).map(({ id, key, line }) => ({
    id: bytes(id),
    key: application ? null : typeof key === 'string' ? bytes(key) : key,
    line,
  }))
  const packet = { scope, effort, offers, exact_offers, wants, exact_wants, replies }
  const frame = inventory.encodeChecked(packet)
  if (frame.length <= MAX_PACKET) return { frame, count: replies.length }

  // Only oversized batches need a search. Let PSIO account for all overhead.
  let lo = 0,
    hi = replies.length
  const encode = (n) =>
    inventory.encodeChecked({ ...packet, replies: replies.slice(0, n) })
  let best = encode(0)
  while (lo + 1 < hi) {
    const mid = Math.floor((lo + hi) / 2)
    const candidate = encode(mid)
    if (candidate.length > MAX_PACKET) hi = mid
    else {
      best = candidate
      lo = mid
    }
  }
  return { frame: best, count: lo }
}

export function pack(...args) {
  return encodeInventory(...args).frame
}

// Direct transports may omit the channel label. This lookup only selects
// a candidate stream. Its receiver still validates the entire packet.
export function inventoryScope(frame) {
  try {
    return hex(inventory.view(frame).get('scope'))
  } catch {
    return undefined
  }
}

function ids(hints, exact) {
  if (hints.length + exact.length > MAX_IDS) return
  const result = []
  for (let i = 0; i < hints.length; ++i) result.push(hints.at(i))
  for (let i = 0; i < exact.length; ++i) result.push(hex(exact.at(i)))
  return result
}

export function unpack(frame, anchored = false, application = false) {
  if (!(frame instanceof Uint8Array) || frame.length > MAX_PACKET) return
  const valid = inventory.validate(frame)
  if (!valid.ok || valid.hasUnknown) return
  const packet = inventory.view(frame)
  const effort = packet.get('effort')
  if (effort < 1 || effort > (anchored ? 8 : 1)) return
  const offers = ids(packet.get('offers'), packet.get('exact_offers'))
  const wants = ids(packet.get('wants'), packet.get('exact_wants'))
  const entries = packet.get('replies')
  if (!offers || !wants || !(offers.length || wants.length || entries.length)) return
  const replies = []
  for (let i = 0; i < entries.length; ++i) {
    const entry = entries.at(i)
    const key = entry.get('key'),
      line = entry.get('line')
    // Admission mode comes from the local room, never the sender.
    if (
      application
        ? key != null || !line.length
        : ![2, 3].includes(key?.[0]) || line.length < 6
    ) return
    const id = hex(entry.get('id'))
    replies.push({ hint: short(id), id, key, line })
  }
  return { scope: packet.get('scope'), effort, offers, wants, replies }
}
