// The arithmetic of a chart: where a value sits on an axis, and which
// round values the axis is marked at. No drawing here.

/** Round values covering `min` to `max`, about `count` of them. */
export const ticks = (min: number, max: number, count = 4): number[] => {
    if (!(max > min)) max = min + (min === 0 ? 1 : Math.abs(min) * 0.1);
    const rough = (max - min) / count;
    const power = Math.pow(10, Math.floor(Math.log10(rough)));
    const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => s >= rough) ?? 10 * power;
    const first = Math.floor(min / step) * step;
    const out: number[] = [];
    for (let value = first; value < max + step / 2; value += step) out.push(Number(value.toPrecision(12)));
    if (out[out.length - 1] < max) out.push(Number((out[out.length - 1] + step).toPrecision(12)));
    return out;
};

/** The axis for values between `min` and `max`: its marks, and its ends. */
export const axis = (min: number, max: number, fromZero: boolean) => {
    const marks = ticks(fromZero ? Math.min(0, min) : min, max);
    return { marks, low: marks[0], high: marks[marks.length - 1] };
};

/** A value's place between `from` and `to` as `low`..`high` runs. */
export const place = (value: number, low: number, high: number, from: number, to: number): number =>
    high === low ? from : from + ((value - low) / (high - low)) * (to - from);

/** The x of each of `n` evenly spaced columns' middles between `left` and `right`. */
export const columns = (n: number, left: number, right: number): number[] => {
    if (n <= 1) return n === 1 ? [(left + right) / 2] : [];
    const step = (right - left) / n;
    return Array.from({ length: n }, (_, i) => left + step * (i + 0.5));
};

/** Which column an x falls in. */
export const columnAt = (x: number, n: number, left: number, right: number): number =>
    Math.max(0, Math.min(n - 1, Math.floor(((x - left) / (right - left)) * n)));
