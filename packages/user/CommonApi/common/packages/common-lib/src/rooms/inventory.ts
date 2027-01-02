// Public room inventory. Rust owns the schema and byte vectors in XRooms/tests/inventory.rs.
import { PsszSchema } from '../../../../../../../../external/psio/js/src/pssz.ts'
import { inventorySchema } from './inventory-schema.ts'
import { bytes, hex } from './codec.ts'

export type InventoryId = string | bigint
export type Entry = {
  id: string
  key?: string | Uint8Array | null
  line: Uint8Array
}
interface Inventory {
  scope: Uint8Array
  effort: number
  offers: bigint[]
  exact_offers: Uint8Array[]
  wants: bigint[]
  exact_wants: Uint8Array[]
  replies: { id: Uint8Array; key: Uint8Array | null; line: Uint8Array }[]
}
type Reply = {
  id: string
  hint: bigint
  key: Uint8Array | null
  line: Uint8Array
}
import type { RecordView } from '../../../../../../../../external/psio/js/src/pssz.ts'
export const inventory = PsszSchema.decode(inventorySchema).type<
  Inventory,
  RecordView
>('Inventory')
export const MAX_PACKET = 12288,
  MAX_IDS = 32
const MAX_LINES = 16
export const compact = (id: InventoryId): id is bigint => typeof id === 'bigint'
export const short = (id: InventoryId) =>
  compact(id) ? id : BigInt('0x' + id.slice(0, 16))

function split(ids: InventoryId[]): [bigint[], Uint8Array[]] {
  const hints = [],
    exact = []
  for (const id of ids) {
    if (compact(id)) hints.push(id)
    else exact.push(bytes(id))
  }
  return [hints, exact]
}

export function encodeInventory(
  scope: Uint8Array,
  advertised: InventoryId[],
  requested: InventoryId[],
  entries: Entry[],
  effort = 1,
  application = false,
) {
  const [offers, exact_offers] = split(advertised)
  const [wants, exact_wants] = split(requested)
  const replies = entries.slice(0, MAX_LINES).map(({ id, key, line }) => ({
    id: bytes(id),
    key: application
      ? null
      : typeof key === 'string'
        ? bytes(key)
        : (key ?? null),
    line,
  }))
  const packet = {
    scope,
    effort,
    offers,
    exact_offers,
    wants,
    exact_wants,
    replies,
  }
  const frame = inventory.encodeChecked(packet)
  if (frame.length <= MAX_PACKET) return { frame, count: replies.length }

  // Only oversized batches need a search. Let PSIO account for all overhead.
  let lo = 0,
    hi = replies.length
  const encode = (n: number) =>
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

export function pack(...args: Parameters<typeof encodeInventory>) {
  return encodeInventory(...args).frame
}

// Direct transports may omit the channel label. This lookup only selects
// a candidate stream. Its receiver still validates the entire packet.
export function inventoryScope(frame: Uint8Array) {
  try {
    return hex(inventory.view(frame).get('scope') as Uint8Array)
  } catch {
    return undefined
  }
}

function ids(hints: bigint[], exact: Uint8Array[]): InventoryId[] {
  return exact.length ? [...hints, ...exact.map(hex)] : hints
}

// Validate once while decoding. Borrowed bytes never outlive receive()
// unless the pull queue takes its own snapshot.
export function unpack(
  frame: Uint8Array,
  anchored = false,
  application = false,
) {
  if (!(frame instanceof Uint8Array) || frame.length > MAX_PACKET) return
  let packet: Inventory
  try {
    packet = inventory.decode(frame, { rejectUnknown: true, borrowBytes: true })
  } catch {
    return
  }
  const { scope, effort, offers, wants, exact_offers, exact_wants } = packet
  if (effort < 1 || effort > (anchored ? 8 : 1)) return
  const advertised = offers.length + exact_offers.length
  const requested = wants.length + exact_wants.length
  if (
    advertised > MAX_IDS ||
    requested > MAX_IDS ||
    !(advertised || requested || packet.replies.length)
  )
    return
  const replies: Reply[] = []
  for (const { id: raw, key, line } of packet.replies) {
    if (
      application
        ? key !== null || !line.length
        : !key || (key[0] !== 2 && key[0] !== 3) || line.length < 6
    )
      return
    const id = hex(raw)
    replies.push({ hint: short(id), id, key, line })
  }
  return {
    scope,
    effort,
    offers: ids(offers, exact_offers),
    wants: ids(wants, exact_wants),
    replies,
  }
}
