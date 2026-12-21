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
