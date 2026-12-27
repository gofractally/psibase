import type { FxOffer } from "@/lib/graphql";

type Key = string;

const keyOf = (from: number, to: number, creditor: boolean): Key =>
    `${from}:${to}:${creditor ? 1 : 0}`;

export type OrderItem =
    | {
          kind: "two-way";
          key: string;
          /** The lower asset id, so the pair reads the same every time. */
          a: number;
          b: number;
          /** a → b, the side that opens trades. */
          forward: FxOffer;
          /** b → a, the side that opens trades. */
          back: FxOffer;
          /** All four rows, for removal. */
          rows: FxOffer[];
      }
    | { kind: "single"; key: string; row: FxOffer };

/**
 * A two-way rate is posted as four rows: each direction, for each debt side.
 * Show those as one order. A pair only counts as two-way when all four rows
 * exist with no flat fee and the same rate on both sides of a direction.
 * Anything else stays a single row, so nothing is hidden.
 */
export function groupFxOffers(rows: FxOffer[]): OrderItem[] {
    const byKey = new Map<Key, FxOffer>();
    for (const row of rows) {
        byKey.set(keyOf(row.fromAsset, row.toAsset, row.posterIsCreditor), row);
    }
    const consumed = new Set<Key>();
    const items: OrderItem[] = [];

    for (const row of rows) {
        const rowKey = keyOf(row.fromAsset, row.toAsset, row.posterIsCreditor);
        if (consumed.has(rowKey)) continue;

        const a = Math.min(row.fromAsset, row.toAsset);
        const b = Math.max(row.fromAsset, row.toAsset);
        const forwardCreditor = byKey.get(keyOf(a, b, true));
        const forwardDebtor = byKey.get(keyOf(a, b, false));
        const backCreditor = byKey.get(keyOf(b, a, true));
        const backDebtor = byKey.get(keyOf(b, a, false));
        // A rebook-only row is a settle offer, never half of a two-way rate.
        const full =
            forwardCreditor &&
            !forwardCreditor.rebookOnly &&
            !backCreditor?.rebookOnly &&
            forwardDebtor &&
            backCreditor &&
            backDebtor &&
            [forwardCreditor, forwardDebtor, backCreditor, backDebtor].every(
                (r) => Number(r.feeFixed || "0") === 0,
            ) &&
            forwardCreditor.fxRate === forwardDebtor.fxRate &&
            backCreditor.fxRate === backDebtor.fxRate;

        if (full) {
            const four = [
                forwardCreditor,
                forwardDebtor,
                backCreditor,
                backDebtor,
            ];
            for (const r of four) {
                consumed.add(keyOf(r.fromAsset, r.toAsset, r.posterIsCreditor));
            }
            items.push({
                kind: "two-way",
                key: `two-way-${a}-${b}`,
                a,
                b,
                forward: forwardCreditor,
                back: backCreditor,
                rows: four,
            });
            continue;
        }

        consumed.add(rowKey);
        items.push({ kind: "single", key: `single-${rowKey}`, row });
    }
    return items;
}
