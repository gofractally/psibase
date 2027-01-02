// Public room inventory. Rust owns the schema and byte vectors in XRooms/tests/inventory.rs.
import { PsszSchema } from '../../../../../../../../external/psio/js/src/pssz.ts'
import { BinaryId } from './inventory-id.ts'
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
import type {
  PsszCursor,
  RecordView,
} from '../../../../../../../../external/psio/js/src/pssz.ts'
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

type Outbound = InventoryId | BinaryId
function split(ids: Outbound[]): [bigint[], Uint8Array[]] {
  const hints = [],
    exact = []
  for (const id of ids) {
    if (id instanceof BinaryId) {
      if (id.raw) exact.push(id.raw)
      else hints.push(id.wireHint())
    } else if (compact(id)) hints.push(id)
    else exact.push(bytes(id))
  }
  return [hints, exact]
}

export function encodeInventory<T extends Entry>(
  scope: Uint8Array,
  advertised: Outbound[],
  requested: Outbound[],
  entries: T[],
  effort = 1,
  application = false,
  replyId: (entry: T) => Uint8Array = (e) => bytes(e.id),
) {
  const [offers, exact_offers] = split(advertised)
  const [wants, exact_wants] = split(requested)
  const replies = entries.slice(0, MAX_LINES).map((entry) => {
    const { key, line } = entry
    return {
      id: replyId(entry),
      key: application
        ? null
        : typeof key === 'string'
          ? bytes(key)
          : (key ?? null),
      line,
    }
  })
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

// PSIO has already validated the shape, offsets and bounds. Check the whole
// room policy before applying even the first advertisement or work hint.
export function validInventory(
  packet: PsszCursor,
  anchored: boolean,
  application: boolean,
) {
  const effort = packet.get('effort').byte(0)
  if (effort < 1 || effort > (anchored ? 8 : 1)) return false
  const advertised =
    packet.get('offers').length + packet.get('exact_offers').length
  const requested =
    packet.get('wants').length + packet.get('exact_wants').length
  const replies = packet.get('replies')
  if (
    advertised > MAX_IDS ||
    requested > MAX_IDS ||
    !(advertised || requested || replies.length)
  )
    return false
  for (let i = 0; i < replies.length; ++i) {
    const reply = replies.at(i)
    const key = reply.get('key').optional()
    const length = reply.get('line').byteLength
    if (
      application
        ? key !== null || !length
        : !key || (key.byte(0) !== 2 && key.byte(0) !== 3) || length < 6
    )
      return false
  }
  return true
}

// Materialized adapter for tests and diagnostics. Production consumes cursors.
function ids(hints: PsszCursor, exact: PsszCursor) {
  const result: InventoryId[] = []
  for (let i = 0; i < hints.length; ++i) result.push(hints.at(i).bigint())
  for (let i = 0; i < exact.length; ++i) result.push(hex(exact.at(i).bytes()))
  return result
}
const diagnostic = inventory.validatedReader({ rejectUnknown: true })

export function unpack(
  frame: Uint8Array,
  anchored = false,
  application = false,
) {
  if (!(frame instanceof Uint8Array) || frame.length > MAX_PACKET) return
  try {
    return diagnostic.read(frame, (packet) => {
      if (!validInventory(packet, anchored, application)) return
      const list = packet.get('replies')
      const replies: Reply[] = []
      for (let i = 0; i < list.length; ++i) {
        const entry = list.at(i)
        const id = hex(entry.get('id').bytes())
        replies.push({
          hint: short(id),
          id,
          key: entry.get('key').optional()?.bytes() ?? null,
          line: entry.get('line').bytes(),
        })
      }
      return {
        scope: packet.get('scope').bytes(),
        effort: packet.get('effort').byte(0),
        offers: ids(packet.get('offers'), packet.get('exact_offers')),
        wants: ids(packet.get('wants'), packet.get('exact_wants')),
        replies,
      }
    })
  } catch {
    return
  }
}
