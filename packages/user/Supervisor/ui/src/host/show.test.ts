// @vitest-environment node
// THE PACKED RECORD OF A SHOW, held to the broker's own cases: rust/psibase_broker/tests/data/packed-show-record.json,
// which the broker's test writes and holds to the Rust record (`show::Show`). The file is read, not copied. In it a
// number is decimal digits in a string and bytes are hex; a member whose name ends in Text is for a person and is
// not read here. EVERY ROW THE FILE HAS IS WALKED.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { bool, list, optional, record, u64 } from "../../../../../../external/psio/js/src/index";
import { fromHex } from "./host";
import { Places, type Show, requestOf, showOf, ticketOf, ticketOfChannel } from "./show";

type Row = { name: string; root: string; items: { ticket: string; app: string; says: boolean }[]; packed: string };

const ROOT = resolve(import.meta.dirname, "../../../../../..");
const ROWS = (JSON.parse(readFileSync(`${ROOT}/rust/psibase_broker/tests/data/packed-show-record.json`, "utf8")) as { shows: Row[] }).shows;
/** What a row says its record holds, every number whole. */
const stated = (row: Row): Show => ({
    root: BigInt(row.root),
    items: row.items.map((item) => ({ ticket: BigInt(item.ticket), app: BigInt(item.app), says: item.says })),
});
/** What comes of `bytes` read as the record: `read` or `refused`. */
const came = (bytes: Uint8Array): string => {
    try {
        showOf(bytes);
        return "read";
    } catch {
        return "refused";
    }
};

describe("the packed record of a show, as the broker hands it to this host", () => {
    it("each row of the broker's file reads as the members the file states: the root, and each stored action's ticket, app and whether that app says what it is", () => {
        expect(ROWS.map((row) => [row.name, showOf(fromHex(row.packed))])).toEqual(ROWS.map((row) => [row.name, stated(row)]));
        // (The rows by name: a file of no rows would hold nothing.)
        expect(ROWS.map((row) => row.name)).toEqual(["nothing", "one-that-its-app-says", "three-of-which-one-is-said", "the-greatest-numbers"]);
    });

    it("a record that holds a member this host does not know, in the show or in a stored action of it, is refused and not read in part", () => {
        const item = { ticket: u64, app: u64, says: bool };
        const values = { root: 7n, items: [{ ticket: 1n, app: 2n, says: true }] };
        // (Packed here by the tree's one codec, as a broker that knew one member more would pack it: a member added at the end.)
        const longerShow = record("Show", { root: u64, items: list(record("ShowItem", item)), more: optional(u64) }).encodeChecked({ ...values, more: 3n });
        const longerItem = record("Show", { root: u64, items: list(record("ShowItem", { ...item, more: optional(u64) })) }).encodeChecked({ root: 7n, items: [{ ticket: 1n, app: 2n, says: true, more: 3n }] });
        // The same values with no member more are read: what is refused is the member.
        const plain = record("Show", { root: u64, items: list(record("ShowItem", item)) }).encodeChecked(values);
        expect([came(plain), came(longerShow), came(longerItem)]).toEqual(["read", "refused", "refused"]);
    });
});

describe("the name of a channel that shows one stored action, and this host's number for a page that has some shown", () => {
    it("a ticket's number is the decimal digits of a whole number of 64 bits from 1 on, as text, and nothing else is one: not nought, not a nought in front, not a sign, a space or a point, not 2 to the 64th, and not a number that is no text", () => {
        const most = 18446744073709551615n;
        const none = ["0", "07", "+7", "-7", " 7", "7 ", "7.0", "0x7", "7n", "", `${most + 1n}`, "99999999999999999999", "100000000000000000000", 7, 7n, null, undefined, ["7"]];
        expect(["1", "7", `${most}`, ...none].map((said) => ticketOf(said))).toEqual([1n, 7n, most, ...none.map(() => undefined)]);
    });

    it("a channel's name says a ticket as `show/` and that number: any other name is no such channel's, and one that begins so and says no ticket is nobody's", () => {
        const others = ["dock", "dock/show", "board:1:show/1", "shows/1", "Show/1", "show", " show/1", ""];
        const nobodys = ["show/", "show/0", "show/07", "show/1/2", "show/x", "show/ 1", "show/18446744073709551616"];
        expect(["show/1", "show/18446744073709551615", ...others, ...nobodys].map((name) => ticketOfChannel(name))).toEqual([
            1n,
            18446744073709551615n,
            ...others.map(() => undefined),
            ...nobodys.map(() => null),
        ]);
    });

    it("a page has one number from its first show until it goes; another page has another; and a page that has some shown again after it went has a new one", () => {
        const places = new Places<object>();
        const [first, second] = [{}, {}];
        expect([places.of(first), places.of(second), places.of(first), places.gone(first), places.gone(first), places.of(first), places.of(second), places.gone({})]).toEqual([1, 2, 1, 1, undefined, 3, 2, undefined]);
    });

    it("the request a show names as its root is that number as this host counts its requests, and a root past what a number holds exactly names none: it is not rounded to a request of this host's", () => {
        const exact = 9007199254740991n;
        expect([0n, 1n, exact, exact + 1n, exact + 2n, 18446744073709551615n].map(requestOf)).toEqual([0, 1, Number(exact), undefined, undefined, undefined]);
    });
});
