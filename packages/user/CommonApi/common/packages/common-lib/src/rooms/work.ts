import type { RoomPolicy } from '../rooms.ts'
export type WorkHint = { work: number; workUntil: number }
type Policy = RoomPolicy & {
  wait?: number
  adminsOnly?: boolean
  incarnation?: string
}
export type { Policy }
// Stream-local, event driven. Only committed live lines count as pressure.
// Empty seconds are evaluated lazily, so quiet rooms need no sampler.
export function workMeter(
  floor: number,
  adaptive: RoomPolicy['adaptive'],
  now: () => number,
) {
  const max = adaptive?.max ?? floor
  const target = adaptive?.target ?? 0
  let bits = floor,
    peak = bits,
    rises = 0,
    falls = 0
  let second = Math.floor(now() / 1000),
    count = 0,
    hot = 0,
    cold = 0
  const clock = () => {
    const end = Math.floor(now() / 1000)
    if (adaptive && end > second) {
      // At most seven decreases can be useful after a long idle period.
      const windows = Math.min(81, end - second)
      second = end
      for (let i = 0; i < windows; i++) {
        hot = count * 5 > target * 4 ? hot + 1 : 0
        cold = count * 5 < target * 2 ? cold + 1 : 0
        count = 0
        if (hot === 3) {
          hot = 0
          if (bits < max) {
            ++bits
            ++rises
            peak = Math.max(peak, bits)
          }
        } else if (cold === 10) {
          cold = 0
          if (bits > floor) {
            --bits
            ++falls
          }
        }
      }
    }
    return bits
  }
  return {
    bits: clock,
    observe() {
      clock()
      ++count
    },
    // Neighbors cannot lower the local admission floor. Allow a strict
    // majority of fresh hints to buy at most one extra bit on publication.
    publish(neighbors: Iterable<WorkHint> = []) {
      const n = clock()
      if (!adaptive || n === max) return n
      let up = 0,
        total = 0
      const t = now()
      for (const l of neighbors) {
        total++
        if (l.workUntil > t && l.work > n) up++
      }
      return up * 2 > total ? n + 1 : n
    },
    stats() {
      return { bits: clock(), floor, max, peak, rises, falls }
    },
  }
}

// A host may resolve the requested final block asynchronously. The WASM
// binding still checks the exact height and the signed block hint.
export async function policyAt(p: Policy, work: number, block?: number) {
  if (!work) return p
  const start = await p.start?.(block)
  if (!start) return null
  return { ...p, work, start: () => start }
}
