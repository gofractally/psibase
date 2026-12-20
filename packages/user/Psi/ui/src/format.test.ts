// How figures and times are said, and what is taken as an amount.
import { describe, expect, it } from "vitest";

import { amount, axisShort, dayIn, dayOf, left, lengthOf, moons, percent, priceOf, share, short, tickFar, tickOf, typedAmount, u64, when, yearlyOf } from "./format";

describe("figures", () => {
    // THE FAULT THIS CATCHES: an amount written short of its places, or grouped from the wrong end.
    it("writes every decimal place, the whole part in threes", () => {
        expect(amount(0n, 4)).toBe("0.0000");
        expect(amount(5n, 4)).toBe("0.0005");
        expect(amount(199795229445n, 4)).toBe("19,979,522.9445");
        expect(amount(400000n, 8)).toBe("0.00400000");
        expect(amount(1234567n, 0)).toBe("1,234,567");
        // Beyond what a double holds exactly.
        expect(amount(18446744073709551615n, 4)).toBe("1,844,674,407,370,955.1615");
    });

    // THE FAULTS THIS CATCHES: dates years apart said by their day and month alone, so that two of them read
    // the same; an axis value too long for the room beside the plot, or cut to the wrong unit.
    it("says a far axis by the month, and an axis value in a few characters", () => {
        const day = Date.UTC(2027, 11, 13) / 1000;
        expect([tickFar(day, 28 * 86400), tickFar(day, 27 * 86400), tickFar(13000, 1000)]).toEqual(["2027-12", "12-13", "03:36"]);
        expect([axisShort(0), axisShort(0.5), axisShort(250), axisShort(500000), axisShort(999999), axisShort(1500000), axisShort(2e9)]).toEqual(["0", "0.5", "250", "500,000", "1,000,000", "1.5M", "2B"]);
    });

    it("writes a yield kept in hundredths of a percent as a percentage", () => {
        expect([percent(1323n), percent(0n), percent(5n), percent(100000000n)]).toEqual(["13.23%", "0.00%", "0.05%", "1,000,000.00%"]);
    });

    // THE FAULTS THIS CATCHES: a price the plugin says is something and under the smallest unit written as a row of
    // zeros, or one that is nothing written as small; the most that is said of a yield written as the yield.
    it("says a price under the smallest unit as less than it, and the most of a yield as at least that", () => {
        expect([priceOf(2500n, 4, false), priceOf(0n, 4, true), priceOf(0n, 8, true), priceOf(0n, 4, false)]).toEqual(["0.2500", "<0.0001", "<0.00000001", "0.0000"]);
        expect([yearlyOf(1323n, false), yearlyOf(100000000n, true), yearlyOf(100000000n, true, true), yearlyOf(100000000n, false, true)]).toEqual(["13.23%", "≥1,000,000.00%", "at least 1,000,000.00%", "1,000,000.00%"]);
    });

    // THE FAULTS THIS CATCHES: a share rounded up past what it is, or a part that is something said to be
    // nothing; a share of nothing; a large figure cut to the wrong unit.
    it("says a part's share of a whole, and a large amount in a few characters", () => {
        expect([share(9861000000n, 10040000000n), share(49000000n, 10040000000n), share(5n, 5n), share(0n, 5n)]).toEqual(["98.2%", "0.4%", "100.0%", "0.0%"]);
        // 0.0999…% is not a tenth; one unit of a billion is something.
        expect([share(999n, 1000000n), share(1n, 1000000000n)]).toEqual(["<0.1%", "<0.1%"]);
        expect([share(1n, 0n), share(0n, 0n)]).toEqual(["none", "none"]);
        expect([short(10040000000n, 4), short(9999999999n, 4), short(12345678n, 4), short(5n, 4)]).toEqual(["1.0M", "999,999", "1,234", "0"]);
        expect([short(10000000000000n, 4), short(12349999990000n, 4), short(999999999n * 10000n, 4)]).toEqual(["1.00B", "1.23B", "999.9M"]);
    });

    it("takes what a person typed as an amount, or as none", () => {
        expect(typedAmount("5", 4)).toBe(50000n);
        expect(typedAmount("0.004", 8)).toBe(400000n);
        expect(typedAmount(".5", 4)).toBe(5000n);
        expect(typedAmount("5.", 4)).toBe(50000n);
        // Nothing, no digit, a second point, more places than the token has, a sign, nothing at all, too much.
        for (const no of ["", ".", "1.2.3", "0.00001", "-5", "5e3", "1,000", "0", "0.0000", "99999999999999999999"]) expect(typedAmount(no, 4), no).toBeNull();
        expect(typedAmount("1844674407370955.1615", 4)).toBe(18446744073709551615n);
        expect(typedAmount("1844674407370955.1616", 4)).toBeNull();
    });

    it("says a time in UTC, and how long until one", () => {
        expect(when(1798075680)).toBe("2026-12-24 01:28");
        expect(when(1798075680n)).toBe("2026-12-24 01:28");
        expect(dayOf(1798075680)).toBe("2026-12-24");
        // (A day says enough where a period is a day or longer; on a network of ten-minute periods seven bonds would all "mature 2026-12-24".)
        expect(dayIn(1798075680, 86400)).toBe("2026-12-24");
        expect(dayIn(1798075680, 2551443)).toBe("2026-12-24");
        expect(dayIn(1798075680, 600)).toBe("2026-12-24 01:28 UTC");
        expect(left(100, 100)).toBe("now");
        expect(left(100, 90)).toBe("now");
        expect(left(100, 159)).toBe("in 59s");
        // (Each part begins at its own first second: a minute is not "60s", an hour not "60m 00s", a day not "24h 00m".)
        expect(left(100, 160)).toBe("in 1m 00s");
        expect(left(100, 100 + 3599)).toBe("in 59m 59s");
        expect(left(100, 100 + 3600)).toBe("in 1h 00m");
        expect(left(100, 100 + 86399)).toBe("in 23h 59m");
        expect(left(100, 100 + 86400)).toBe("in 1d 0h");
        expect(left(100, 100 + 9 * 60 + 5)).toBe("in 9m 05s");
        expect(left(100, 100 + 3600 + 61)).toBe("in 1h 01m");
        expect(left(100, 100 + 3 * 86400 + 7200)).toBe("in 3d 2h");
        expect(lengthOf(600)).toBe("10 minutes");
        expect(lengthOf(3600)).toBe("60 minutes");
        expect(lengthOf(86400)).toBe("24 hours");
        expect(lengthOf(2551443)).toBe("29.53 days");
        expect([moons(1), moons(12)]).toEqual(["1 moon", "12 moons"]);
    });

    // THE FAULT THIS CATCHES: an axis of closings a moon apart marked with the time of day (every mark the
    // same), or one of closings minutes apart marked with the day.
    it("marks an axis with the day where its places are days apart, else with the time of day", () => {
        const at = Date.UTC(2026, 11, 24, 1, 28) / 1000;
        expect(tickOf(at, 2551443)).toBe("12-24");
        expect(tickOf(at, 86400)).toBe("12-24");
        expect(tickOf(at, 86399)).toBe("01:28");
        expect(tickOf(BigInt(at), 600)).toBe("01:28");
    });

    it("hands a call a 64-bit amount as a number where one holds it", () => {
        expect(u64(250000n)).toBe(250000);
        expect(u64(9007199254740991n)).toBe(9007199254740991);
        expect(u64(9007199254740992n)).toBe("9007199254740992");
    });
});
