// What the two services that serve sites, and the one that keeps an account's
// entries, tell of a changed site, as the host reads it (site-changed.ts):
// the bytes are written here as the services write them, not by the reader's
// own declarations where that can be helped.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../sign-in/account-keys";
import { KIND_HISTORY, KIND_UI, eventOf } from "./codec";
import { PLUGIN_PATH, SITE_FILTERS, pluginMayHaveChanged } from "./site-changed";

const { record, field, bytes, fixedBytes, optional, utf8, u8, u32, u64, fromHex, toHex } = psio;

const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
/** psibase::eventKindBit(EventKind::ui). */
const UI = 1n << 56n;
const body = (service: string, type: bigint, data: Uint8Array) => UiEventBody.encodeChecked({ service: accountNumber(service), type, data }) as Uint8Array;

/** packages/user/Ipfs/service/src/store.rs `site_changed`: `account.value.to_le_bytes()`, then the folder's 32 bytes. */
const filesData = (account: string, folder: number) => {
    const data = new Uint8Array(40);
    let n = accountNumber(account);
    for (let i = 0; i < 8; ++i, n >>= 8n) data[i] = Number(n & 0xffn);
    data.fill(folder, 8);
    return data;
};
const SiteFileChanged = record("SiteFileChanged", { site: u64, path: utf8, contentHash: fixedBytes(32) });
const sitesData = (site: string, path: string, hash = 7) => SiteFileChanged.encodeChecked({ site: accountNumber(site), path, contentHash: new Uint8Array(32).fill(hash) }) as Uint8Array;

/**
 * `setcode`'s `EntryChanged` (packages/system/SetCode/service-rs/src/lib.rs): a record that may gain members.
 * Declared here a second time, apart from the reader's own declaration, and held below to the bytes the service
 * makes.
 */
const EntryChanged = record("EntryChanged", { account: u64, kind: u8, hash: fixedBytes(32) });
/** The account's entry of the kind `kind` (1: the pages') is the hash of 32 bytes `hash` from here on; all zeros: it has none any more. */
const entryData = (account: string, kind = 1, hash = 7) => EntryChanged.encodeChecked({ account: accountNumber(account), kind, hash: new Uint8Array(32).fill(hash) }) as Uint8Array;
/**
 * THAT EVENT'S DATA AS THE SERVICE MAKES IT, copied from what the service's own test prints of a real deploy
 * (gofractally/psibase commit 235619e4c71c1e4422b5e2d3c5e5498db2b6aba6, packages/user/Ipfs/service/src/tests/deploy.rs
 * `a_changed_code_entry_is_told_in_these_bytes_and_a_write_that_changes_nothing_is_not_told`). 42 bytes, in four
 * parts: the record's header (one byte, 41: the size of its fixed part), the account `site-app` (8 bytes, least
 * significant first), the kind (1), the hash (32 bytes).
 */
const SERVICE_MADE = { header: "29", account: "000000fde33b9b26", kind: "01", hash: "c90f8fb32f35f8161bd3ba9540b1c14b285175aac72edc5bb608d7385506eb50" };
const serviceMade = () => fromHex(SERVICE_MADE.header + SERVICE_MADE.account + SERVICE_MADE.kind + SERVICE_MADE.hash);

describe("an event's body", () => {
    it("is read as whose it is, of which kind (its kind bit, as a filter names kinds), which of the service's events (its event bit) and its data; bytes that are none are none", () => {
        expect(eventOf(body("ipfs", UI | 2n, Uint8Array.of(1, 2)))).toEqual({ service: accountNumber("ipfs"), kinds: 1, event: 2n, data: Uint8Array.of(1, 2) });
        // (psibase::eventKindBit(EventKind::history), and the block event's bit, the highest there is.)
        expect(eventOf(body("transact", (1n << 57n) | (1n << 55n), Uint8Array.of()))).toEqual({ service: accountNumber("transact"), kinds: 2, event: 1n << 55n, data: Uint8Array.of() });
        // (psibase::EventKind: ui = 0, history = 1; a kind's bit in a filter's `kinds`.)
        expect([KIND_UI, KIND_HISTORY]).toEqual([1, 2]);
        expect(eventOf(Uint8Array.of(1, 2, 3))).toBeUndefined();
        expect(eventOf("text" as unknown as Uint8Array)).toBeUndefined();
    });
});

describe("what the host listens for", () => {
    it("is `ipfs`' UI event of index 1, `sites`' UI event bit 1 and `setcode`'s UI event of index 1 (not its index 0, a change of code), and nothing else of any of them", () => {
        expect(SITE_FILTERS).toEqual([
            { service: "ipfs", bits: 2n, kinds: 1 },
            { service: "sites", bits: 1n, kinds: 1 },
            { service: "setcode", bits: 2n, kinds: 1 },
        ]);
        expect(PLUGIN_PATH).toBe("/client/client-plugin.wasm");
    });
});

describe("whose client plugin may be another", () => {
    it("`ipfs`: the account whose site changed, whatever its new folder (all zeros: it has none now)", () => {
        expect(pluginMayHaveChanged(body("ipfs", UI | 2n, filesData("shop", 7)))).toBe("shop");
        expect(pluginMayHaveChanged(body("ipfs", UI | 2n, filesData("r-profiles", 0)))).toBe("r-profiles");
    });
    it("`ipfs`: not its other event (the account's files changed, index 0), not data of another size, not an account number that is none", () => {
        expect(pluginMayHaveChanged(body("ipfs", UI | 1n, filesData("shop", 7)))).toBeUndefined();
        expect(pluginMayHaveChanged(body("ipfs", UI | 2n, filesData("shop", 7).subarray(0, 8)))).toBeUndefined();
        expect(pluginMayHaveChanged(body("ipfs", UI | 2n, new Uint8Array(40)))).toBeUndefined();
    });
    it("`sites`: the site whose file at the plugin's path changed (stored, replaced or removed), or a file whose path the event could not carry", () => {
        expect(pluginMayHaveChanged(body("sites", UI | 1n, sitesData("profiles", "/client/client-plugin.wasm")))).toBe("profiles");
        expect(pluginMayHaveChanged(body("sites", UI | 1n, sitesData("profiles", "/client/client-plugin.wasm", 0)))).toBe("profiles");
        expect(pluginMayHaveChanged(body("sites", UI | 1n, sitesData("profiles", "")))).toBe("profiles");
    });
    it("`sites`: not another file of the site, not another of its events, not data that is no such record", () => {
        expect(pluginMayHaveChanged(body("sites", UI | 1n, sitesData("profiles", "/index.html")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("sites", UI | 1n, sitesData("profiles", "/client/client-plugin.wasm/")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("sites", UI | 2n, sitesData("profiles", "")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("sites", UI | 1n, Uint8Array.of(1, 2, 3)))).toBeUndefined();
    });
    it("`setcode` (gofractally/psibase#3446): THE BYTES THE SERVICE MAKES name the account whose entry of the pages' kind changed; and what this file makes with psio's record for the same three values is those bytes", () => {
        const made = serviceMade();
        expect(pluginMayHaveChanged(body("setcode", UI | 2n, made))).toBe("site-app");
        expect(toHex(EntryChanged.encodeChecked({ account: accountNumber("site-app"), kind: 1, hash: fromHex(SERVICE_MADE.hash) }) as Uint8Array)).toBe(toHex(made));
        // Their form: 42 bytes, the first of them the header, 41.
        expect([made.length, made[0]]).toEqual([42, 41]);
    });
    it("`setcode`: the account whose entry of the pages' kind (1) changed, whatever its new hash (all zeros: it has no such entry any more)", () => {
        expect(pluginMayHaveChanged(body("setcode", UI | 2n, entryData("shop")))).toBe("shop");
        expect(pluginMayHaveChanged(body("setcode", UI | 2n, entryData("r-profiles", 1, 0)))).toBe("r-profiles");
    });
    it("`setcode`: A RECORD THAT GREW (a member appended, as such a record may gain them) still names its account: how long the data is, is not asked", () => {
        const Grown = record("EntryChanged", { account: u64, kind: u8, hash: fixedBytes(32), later: optional(u32) });
        const grown = Grown.encodeChecked({ account: accountNumber("shop"), kind: 1, hash: new Uint8Array(32).fill(7), later: 5 }) as Uint8Array;
        expect(grown.length).toBeGreaterThan(42);
        expect(pluginMayHaveChanged(body("setcode", UI | 2n, grown))).toBe("shop");
    });
    describe("`setcode`: nobody is named by", () => {
        // (The service's bytes with ONE byte of them changed: the header says 42 where 41 bytes follow.)
        const more = serviceMade();
        more[0] += 1;
        it.each<[string, bigint, Uint8Array]>([
            ["an entry of another kind, 2 (the pages' kind is 1)", 2n, entryData("shop", 2)],
            ["an entry of another kind, 255", 2n, entryData("shop", 255)],
            ["its other event (a change of code, index 0), whatever its data", 1n, entryData("shop")],
            ["bytes cut short by one (the last byte of the hash is not there)", 2n, entryData("shop").subarray(0, 41)],
            ["bytes cut short within the account", 2n, entryData("shop").subarray(0, 5)],
            ["no bytes at all", 2n, new Uint8Array(0)],
            ["a header that says more than is there", 2n, more],
            ["an account number that is none", 2n, EntryChanged.encodeChecked({ account: 0n, kind: 1, hash: new Uint8Array(32).fill(7) }) as Uint8Array],
        ])("%s", (_what, bit, data) => {
            expect(pluginMayHaveChanged(body("setcode", UI | bit, data))).toBeUndefined();
        });
    });
    it("`setcode`: not the 41 bytes of the three values with no header before them: psio's record refuses them by itself (their first byte is read as a header), and no test of a length is made for it", () => {
        for (const bare of [serviceMade().subarray(1), entryData("shop").subarray(1), entryData("r-profiles", 1, 0).subarray(1)]) {
            expect(bare.length).toBe(41);
            expect(EntryChanged.validate(bare).ok).toBe(false);
            expect(pluginMayHaveChanged(body("setcode", UI | 2n, bare))).toBeUndefined();
        }
    });
    it("no other service's event, whatever it carries: the node writes whose an event is", () => {
        expect(pluginMayHaveChanged(body("mallory", UI | 2n, filesData("shop", 7)))).toBeUndefined();
        expect(pluginMayHaveChanged(body("mallory", UI | 1n, sitesData("shop", "")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("mallory", UI | 2n, entryData("shop")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("sites", UI | 2n, filesData("shop", 7)))).toBeUndefined();
        expect(pluginMayHaveChanged(Uint8Array.of(0))).toBeUndefined();
    });
});
