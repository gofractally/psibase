// THE TIMES UNDER THE PRICE CHART. A candle has a slot of a few pixels; a time written under it ("10:30 PM",
// "Dec 16") is many slots wide. Which candles have their time written is said here, so that no two times ever
// stand over one another and none is cut off by the chart's left edge, however few candles there are.

/** The room one time takes on the axis, with the room to the next (11 px figures). */
export const TIME_ROOM = 56;

/**
 * Which of `n` candles, counted from the oldest (0), have their time written under them: `slot` pixels a candle,
 * `most` times across a full chart. Never two nearer than one time is wide, and the first far enough from the left
 * edge to stand whole. A chart of so few candles that none is that far in has the time of its newest alone
 * (`timeAt` says where it stands).
 */
export function timeTicks(n: number, slot: number, most: number): number[] {
    if (n < 1) return [];
    const every = Math.max(Math.ceil(n / most), Math.ceil(TIME_ROOM / slot));
    const ticks: number[] = [];
    for (let i = Math.ceil(every / 2); i < n; i += every) ticks.push(i);
    return ticks.length ? ticks : [n - 1];
}

/** Where the middle of a candle's time stands: under the candle, and never nearer the left edge than half a time. */
export const timeAt = (i: number, slot: number): number => Math.max(TIME_ROOM / 2, i * slot + slot / 2);

// THE PRICES AT THE RIGHT OF THE PRICE CHART, AND THE TAG OF THE LAST PRICE. The tag is drawn on the axis at the last
// price's height, over whatever is there: an axis price at about that height would show from under it, half covered
// or pressed against it. THAT PRICE GIVES WAY: it is not written (its grid line stays, and the tag says a price there).

/** Half the height of the last price's tag; half the height of an axis price as written (11 px figures); the air kept between the two. */
export const TAG_HALF = 9, PRICE_HALF = 6.5, PRICE_AIR = 2; // prettier-ignore

/** Whether the axis price of the grid line at height `y` is written, the last price's tag standing at height `tag`: not where the tag would cover it or stand against it. */
export const priceWritten = (y: number, tag: number): boolean => Math.abs(y - tag) >= TAG_HALF + PRICE_HALF + PRICE_AIR;
