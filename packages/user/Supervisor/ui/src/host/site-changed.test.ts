// What the two services that serve sites tell of a changed site, as the host
// reads it (site-changed.ts): the bytes are written here as the services
// write them, not by the reader's own declarations where that can be helped.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../sign-in/account-keys";
import { eventOf } from "./codec";
import { PLUGIN_PATH, SITE_FILTERS, pluginMayHaveChanged } from "./site-changed";

const { record, field, bytes, fixedBytes, utf8, u64 } = psio;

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

describe("an event's body", () => {
    it("is read as whose it is, which of the service's events (without the kind) and its data; bytes that are none are none", () => {
        expect(eventOf(body("ipfs", UI | 2n, Uint8Array.of(1, 2)))).toEqual({ service: accountNumber("ipfs"), event: 2n, data: Uint8Array.of(1, 2) });
        expect(eventOf(Uint8Array.of(1, 2, 3))).toBeUndefined();
        expect(eventOf("text" as unknown as Uint8Array)).toBeUndefined();
    });
});

describe("the host's own filters", () => {
    it("are `ipfs`' event of index 1 and `sites`' event bit 1, and nothing else of either", () => {
        expect(SITE_FILTERS).toEqual([
            { service: "ipfs", mask: 2n },
            { service: "sites", mask: 1n },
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
    it("no other service's event, whatever it carries: the node writes whose an event is", () => {
        expect(pluginMayHaveChanged(body("mallory", UI | 2n, filesData("shop", 7)))).toBeUndefined();
        expect(pluginMayHaveChanged(body("mallory", UI | 1n, sitesData("shop", "")))).toBeUndefined();
        expect(pluginMayHaveChanged(body("sites", UI | 2n, filesData("shop", 7)))).toBeUndefined();
        expect(pluginMayHaveChanged(Uint8Array.of(0))).toBeUndefined();
    });
});
