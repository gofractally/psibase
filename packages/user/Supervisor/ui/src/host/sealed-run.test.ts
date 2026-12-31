// @vitest-environment node
import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../sign-in/account-keys";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { MAX_SEALED_INPUT, MAX_SEALED_MODULE, MAX_SEALED_RECORDS, type SealedRunRequest, sealedModulePath, sealedRunAsked } from "./sealed-run";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 50));
const MODULE = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0, 7, 7]);
const HASH = createHash("sha256").update(MODULE).digest("hex");
const RECORD = "01" + "ab".repeat(40);
const SEALED = "01" + "cd".repeat(40);
const ARGS = "0a0b";
/** The bytes a hex text stands for, and the hex of bytes: a plugin's call and its answer are hex, the vault's message is bytes. */
const b = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const hex = (given: Uint8Array) => Array.from(given, (byte) => byte.toString(16).padStart(2, "0")).join("");

const { record, field, bytes, u64 } = psio;
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const siteOf = (account: string) => {
    const data = new Uint8Array(40).fill(7);
    let n = accountNumber(account);
    for (let i = 0; i < 8; ++i, n >>= 8n) data[i] = Number(n & 0xffn);
    return UiEventBody.encodeChecked({ service: accountNumber("ipfs"), type: (1n << 56n) | 2n, data }) as Uint8Array;
};

type Vault = (request: SealedRunRequest, holds: Set<string>) => AppKeySaid;
const runs: Vault = (request, holds) => {
    if (request.module) holds.add(hex(request.hash));
    if (!holds.has(hex(request.hash))) return { ok: false, code: "invalid-input", detail: { reason: "module-needed" } };
    return { ok: true, value: { result: request.args, sealed: request.records.map(() => b(SEALED)) } };
};

const made = (vault: Vault = runs, how: { user?: string; told?: string; door?: boolean; site?: Record<string, Uint8Array | Error>; fetches?: boolean } = {}) => {
    const asked: SealedRunRequest[] = [];
    const fetched: string[] = [];
    const holds = new Set<string>();
    const site = how.site ?? { "notes/amounts": MODULE };
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user: how.user ?? "bob",
        ...(how.told ? { told: how.told } : {}),
        chain: "c0ffee",
        ...(how.door === false ? {} : { appKeys: async (request: AppKeyRequest) => (asked.push(request as SealedRunRequest), vault(request as SealedRunRequest, holds)) }),
        ...(how.fetches === false
            ? {}
            : {
                  sealedModule: async (app: string, module: string) => {
                      fetched.push(`${app}${sealedModulePath(module)}`);
                      const file = site[`${app}/${module}`];
                      if (file instanceof Error) throw file;
                      return file;
                  },
              }),
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number; reads?: true }>;
        plugins: Map<string, Promise<boolean>>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        siteChanged(block: number, body: Uint8Array): void;
    };
    const waiting = new Map<number, () => void>();
    inner.answer = (id, method, json) => {
        answers.push({ id, method, json });
        waiting.get(id)?.();
    };
    let last = 100;
    const ask = async (app: string, args: object, call: Partial<HostCall> = {}) => {
        const id = ++last;
        const answered = new Promise<void>((resolve) => waiting.set(id, resolve));
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification: false, method: "sealed_run", json: JSON.stringify(args), ...call } as unknown as HostCall);
        await (call.notification ? turns() : answered);
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    return { asked, fetched, holds, ask, inner, site };
};

const SUM = { module: "amounts", method: "sum", records: [RECORD], args: ARGS };
const OTHER_BUILD = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0, 9, 9]);
const OTHER_HASH = createHash("sha256").update(OTHER_BUILD).digest("hex");
const PROVE = { package: "tools", module: "prove", hash: HASH, method: "sum", records: [RECORD], args: ARGS };
const SHARED = { method: "sealed_run_shared" } as Partial<HostCall>;

describe("the host call `sealed_run`", () => {
    it("runs the module of the app WHOSE PLUGIN ASKS, from that app's own site, and names that app to the vault: an argument that names an app or an account is not read", async () => {
        const h = made();
        const said = await h.ask("notes", { ...SUM, app: "chat", account: "alice" });
        expect(said).toEqual({ method: "ok", value: { declined: 0, result: ARGS, sealed: [SEALED] } });
        expect(h.fetched).toEqual(["notes/client/sealed/amounts.wasm"]);
        expect(h.asked.map((request) => Object.keys(request).sort())).toEqual([
            ["app", "args", "hash", "method", "op", "records"],
            ["app", "args", "hash", "method", "module", "op", "records"],
        ]);
        expect(h.asked[1]).toEqual({ op: "ks/sealed-run", app: "notes", hash: b(HASH), module: MODULE, method: "sum", records: [b(RECORD)], args: b(ARGS) });
    });

    it("takes the app from the broker's stamp, not from the name of the module that asked", async () => {
        const h = made();
        expect(await h.ask("notes", SUM, { from: "chat" })).toMatchObject({ method: "ok" });
        expect(h.fetched).toEqual(["notes/client/sealed/amounts.wasm"]);
        expect(h.asked.map((request) => request.app)).toEqual(["notes", "notes"]);
    });

    it("names the module to the vault by the SHA-256 of the bytes it fetched, 32 bytes, and sends the module's bytes only when the vault asks for them", async () => {
        const h = made();
        await h.ask("notes", SUM);
        await h.ask("notes", SUM);
        expect(h.asked.map((request) => [request.hash, request.module !== undefined])).toEqual([
            [b(HASH), false],
            [b(HASH), true],
            [b(HASH), false],
        ]);
        expect(h.fetched).toHaveLength(1);
    });

    it("takes bytes as hex (of either case) or as numbers, and an empty list of records: the vault is asked with bytes, and the call is answered in hex", async () => {
        const h = made();
        expect(await h.ask("notes", { module: "amounts", method: "put", records: [], args: [10, 11] })).toEqual({ method: "ok", value: { declined: 0, result: ARGS, sealed: [] } });
        expect(h.asked.at(-1)).toMatchObject({ records: [], args: b(ARGS) });
        expect(await h.ask("notes", { module: "amounts", method: "put", records: [[1, 171]], args: "0A0B" })).toEqual({ method: "ok", value: { declined: 0, result: ARGS, sealed: [SEALED] } });
        expect(h.asked.at(-1)).toMatchObject({ records: [b("01ab")], args: b(ARGS) });
    });

    it("fetches the app's module again once the app's site changed", async () => {
        const h = made();
        h.inner.plugins.set("notes", Promise.resolve(true));
        h.inner.plugins.set("chat", Promise.resolve(true));
        await h.ask("notes", SUM);
        h.inner.siteChanged(9, siteOf("chat"));
        await h.ask("notes", SUM);
        expect(h.fetched).toHaveLength(1);
        const next = Uint8Array.from([...MODULE, 1]);
        h.site["notes/amounts"] = next;
        h.inner.siteChanged(10, siteOf("notes"));
        await h.ask("notes", SUM);
        expect(h.fetched).toHaveLength(2);
        expect(h.asked.at(-1)).toMatchObject({ hash: b(createHash("sha256").update(next).digest("hex")), module: next });
    });

    it("says a module's own refusal as an answer, with the module's code", async () => {
        const h = made((request, holds) => (runs(request, holds).ok ? { ok: false, code: "invalid-input", detail: { reason: "module-declined", code: 3 } } : runs(request, holds)));
        expect(await h.ask("notes", SUM)).toEqual({ method: "ok", value: { declined: 3, result: "", sealed: [] } });
    });

    it.each([
        ["a locked vault", { code: "locked" }, "vault-locked: "],
        ["a vault kept apart from this page", { code: "not-here", detail: { partition: true } }, "vault-apart: "],
        ["a vault that is not on this device", { code: "not-here" }, "vault-locked: "],
        ["keys not set up on this page", { code: "no-secret" }, "vault-apart: "],
        ["a record that does not open", { code: "invalid-input", detail: { reason: "not-sealed-here", index: 2 } }, "host: sealed_run: record 2 was not sealed by amounts"],
        ["a file that is no sealed module", { code: "invalid-input", detail: { reason: "module-refused" }, message: "a sealed module has no start function" }, "host: sealed_run: amounts is not a sealed module: a sealed module has no start function"],
        ["a module that stopped", { code: "invalid-input", detail: { reason: "module-failed" }, message: "the module stopped before it answered" }, "host: sealed_run: amounts failed: the module stopped before it answered"],
        ["a refusal without a code of the module's", { code: "invalid-input", detail: { reason: "module-declined", code: 0 } }, "host: sealed_run: the module refused without a code"],
        ["a request the vault calls malformed", { code: "invalid-input" }, "host: the vault refused the request as malformed"],
        ["a vault that could not be asked", { code: "unavailable" }, "host: the vault could not be asked"],
        ["an answer that is not one", { ok: true, value: { result: "zz", sealed: [] } }, "host: the vault's answer was not understood"],
        ["an answer whose result is the hex of bytes", { ok: true, value: { result: ARGS, sealed: [] } }, "host: the vault's answer was not understood"],
        ["an answer whose result is a buffer, not an array of bytes", { ok: true, value: { result: b(ARGS).buffer, sealed: [] } }, "host: the vault's answer was not understood"],
        ["an answer with no result", { ok: true, value: { sealed: [] } }, "host: the vault's answer was not understood"],
        ["an answer whose sealed bytes are not bytes", { ok: true, value: { result: b(""), sealed: [7] } }, "host: the vault's answer was not understood"],
        ["an answer whose sealed bytes are the hex of bytes", { ok: true, value: { result: b(ARGS), sealed: [SEALED] } }, "host: the vault's answer was not understood"],
        ["an answer whose sealed records are no list", { ok: true, value: { result: b(ARGS), sealed: b(SEALED) } }, "host: the vault's answer was not understood"],
    ])("fails for %s, in its own words", async (_what, vaultSays, words) => {
        const h = made(() => ({ ok: false, ...vaultSays }) as AppKeySaid);
        const said = await h.ask("notes", SUM);
        expect(said?.method).toBe("error");
        expect(String(said?.value)).toContain(words);
    });

    it("fails where the app's site has no such module, or its file is too large, or the node did not give it; the vault is not asked, and the next call asks the site again", async () => {
        const h = made(runs, { site: { "notes/large": new Uint8Array(MAX_SEALED_MODULE + 1), "notes/empty": new Uint8Array(), "notes/refused": new Error("refused: the node did not give notes's sealed module (503)") } });
        expect(String((await h.ask("notes", SUM))?.value)).toContain("host: sealed_run: notes has no sealed module amounts on its site (/client/sealed/amounts.wasm)");
        expect(String((await h.ask("notes", { ...SUM, module: "large" }))?.value)).toContain(`at most ${MAX_SEALED_MODULE} bytes`);
        expect(String((await h.ask("notes", { ...SUM, module: "empty" }))?.value)).toContain(`at most ${MAX_SEALED_MODULE} bytes`);
        expect(String((await h.ask("notes", { ...SUM, module: "refused" }))?.value)).toContain("refused: the node did not give");
        expect(h.asked).toEqual([]);
        h.site["notes/amounts"] = MODULE;
        expect((await h.ask("notes", SUM))?.method).toBe("ok");
    });

    it("another app's plugin gets that app's own module of the same name, never this one's", async () => {
        const h = made();
        expect(String((await h.ask("chat", SUM))?.value)).toContain("chat has no sealed module amounts");
        expect(h.fetched).toEqual(["chat/client/sealed/amounts.wasm"]);
    });

    it.each([
        ["a module's name with a path in it", { ...SUM, module: "../chat/amounts" }],
        ["a module's name that is none", { ...SUM, module: "" }],
        ["a method that is no method's name", { ...SUM, method: "Sum" }],
        ["records that are not a list", { ...SUM, records: RECORD }],
        ["a record that is not bytes", { ...SUM, records: ["xyz"] }],
        ["arguments that are not bytes", { ...SUM, args: "0" }],
        ["more records than a call takes", { ...SUM, records: Array(MAX_SEALED_RECORDS + 1).fill("") }],
        ["more bytes than a call takes", { ...SUM, records: ["00".repeat(MAX_SEALED_INPUT)], args: "00" }],
    ])("refuses %s before anything is fetched or asked", async (_what, args) => {
        const h = made();
        const said = await h.ask("notes", args);
        expect(said?.method).toBe("error");
        expect(String(said?.value)).toMatch(/^host: sealed_run: /);
        expect([h.fetched, h.asked]).toEqual([[], []]);
    });

    it("takes a call at the caps", () => {
        expect(typeof sealedRunAsked({ ...SUM, module: "n".repeat(64), method: "m".repeat(64), records: Array(MAX_SEALED_RECORDS).fill(""), args: "" })).toBe("object");
        expect(typeof sealedRunAsked({ ...SUM, records: ["00".repeat(MAX_SEALED_INPUT - 1)], args: "00" })).toBe("object");
    });

    it("is refused inside a call that may only read, in a role, with nobody signed in, and answers a notification nothing", async () => {
        const reads = made();
        reads.inner.open.set(7, { channel: channelOf({ app: "home", send: () => undefined }), id: 1, reads: true });
        expect(String((await reads.ask("notes", SUM, { root: 7 }))?.value)).toContain("host: sealed_run: ");
        const role = made(runs, { told: "treasury" });
        expect(String((await role.ask("notes", SUM))?.value)).toContain("host: sealed_run: ");
        const nobody = made(runs, { user: "" });
        expect(String((await nobody.ask("notes", SUM))?.value)).toContain("not-signed-in: ");
        const told = made();
        expect(await told.ask("notes", SUM, { notification: true })).toBeUndefined();
        for (const h of [reads, role, nobody, told]) expect([h.fetched, h.asked]).toEqual([[], []]);
    });

    it("a host with no vault to ask, or that cannot fetch a module, has no such method", async () => {
        for (const h of [made(runs, { door: false }), made(runs, { fetches: false })]) {
            expect(String((await h.ask("notes", SUM))?.value)).toContain("no such method: sealed_run");
            expect(h.asked).toEqual([]);
        }
    });
});

describe("the host call `sealed_run_shared`", () => {
    it("runs ANOTHER PACKAGE's module, from that package's site, FOR THE APP WHOSE PLUGIN ASKS: the vault is told the asker and the hash, and nothing of the package", async () => {
        const h = made(runs, { site: { "tools/prove": MODULE } });
        expect(await h.ask("notes", PROVE, SHARED)).toEqual({ method: "ok", value: { declined: 0, result: ARGS, sealed: [SEALED] } });
        expect(h.fetched).toEqual(["tools/client/sealed/prove.wasm"]);
        expect(h.asked[1]).toEqual({ op: "ks/sealed-run", app: "notes", hash: b(HASH), module: MODULE, method: "sum", records: [b(RECORD)], args: b(ARGS) });
        expect(h.asked.map((request) => request.app)).toEqual(["notes", "notes"]);
    });

    it("hands the vault nothing where the package's site has another build than the one named, and asks the site again the next time", async () => {
        const h = made(runs, { site: { "tools/prove": OTHER_BUILD } });
        const said = await h.ask("notes", PROVE, SHARED);
        expect(said?.method).toBe("error");
        expect(String(said?.value)).toBe(`host: sealed_run: tools's sealed module prove is not the build that is named: its site has ${OTHER_HASH}, and ${HASH} is named`);
        expect(h.asked).toEqual([]);
        h.site["tools/prove"] = MODULE;
        expect(await h.ask("notes", PROVE, SHARED)).toMatchObject({ method: "ok" });
        expect(h.fetched).toHaveLength(2);
    });

    it("fetches the package's file once more where the one kept from before is another build, and once only", async () => {
        const h = made(runs, { site: { "tools/prove": OTHER_BUILD } });
        expect(await h.ask("notes", { ...PROVE, hash: OTHER_HASH }, SHARED)).toMatchObject({ method: "ok" });
        h.site["tools/prove"] = MODULE;
        expect(await h.ask("notes", PROVE, SHARED)).toMatchObject({ method: "ok" });
        expect(h.fetched).toHaveLength(2);
        expect(String((await h.ask("notes", { ...PROVE, hash: OTHER_HASH }, SHARED))?.value)).toContain("is not the build that is named");
        expect(h.fetched).toHaveLength(3);
        expect(h.asked.map((request) => request.hash)).toEqual([b(OTHER_HASH), b(OTHER_HASH), b(HASH), b(HASH)]);
    });

    it("says what is wrong with the package or the hash, and asks nobody", async () => {
        const h = made(runs, { site: { "tools/prove": MODULE } });
        for (const wrong of [{ package: "Tools" }, { package: "" }, { package: "a/b" }, { package: undefined }, { hash: HASH.slice(1) }, { hash: HASH.toUpperCase() }, { hash: `${HASH.slice(0, 63)}g` }, { hash: undefined }]) {
            const said = await h.ask("notes", { ...PROVE, ...wrong }, SHARED);
            expect(said?.method).toBe("error");
            expect(String(said?.value)).toMatch(/^host: sealed_run_shared: the (package is not an app's name|hash is the SHA-256 of the module's bytes)/);
        }
        expect(h.fetched).toEqual([]);
        expect(h.asked).toEqual([]);
    });

    it("is `sealed_run` in everything else: a package and a hash in the arguments of `sealed_run` are not read, and the vault's words name the package's module", async () => {
        const h = made(runs, { site: { "notes/prove": MODULE, "tools/prove": OTHER_BUILD } });
        expect(await h.ask("notes", { ...PROVE, hash: OTHER_HASH })).toMatchObject({ method: "ok" });
        expect(h.fetched).toEqual(["notes/client/sealed/prove.wasm"]);
        expect(h.asked[0].hash).toEqual(b(HASH));
        const refuses = made(() => ({ ok: false, code: "invalid-input", detail: { reason: "not-sealed-here", index: 0 } }), { site: { "tools/prove": MODULE } });
        expect(String((await refuses.ask("notes", PROVE, SHARED))?.value)).toBe("host: sealed_run_shared: record 0 was not sealed by tools's prove for this app and account, or was changed");
        const reads = made(runs, { site: { "tools/prove": MODULE } });
        reads.inner.open.set(7, { channel: channelOf({ app: "home", send: () => undefined }), id: 1, reads: true });
        expect(String((await reads.ask("notes", PROVE, { ...SHARED, root: 7 }))?.value)).toContain("host: sealed_run_shared: ");
        expect(reads.asked).toEqual([]);
    });
});

describe("the libraries a sealed module calls", () => {
    const sha = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");
    const library = (from: string, module: string, mark: number) => ({ package: from, module, bytes: Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0, 3, mark]) });
    const PROVER = library("tools", "prove", 1);
    const CURVE = library("range-proof", "curve.v2", 2);
    const lacks = (one: ReturnType<typeof library>, hash = sha(one.bytes)): AppKeySaid => ({ ok: false, code: "invalid-input", detail: { reason: "library-needed", package: one.package, module: one.module, hash } });
    const calling = (libraries: ReturnType<typeof library>[]): Vault => (request, holds) => {
        if (request.module) holds.add(hex(request.hash));
        for (const bytes of request.libraries ?? []) holds.add(sha(bytes));
        if (!holds.has(hex(request.hash))) return { ok: false, code: "invalid-input", detail: { reason: "module-needed" } };
        const lacking = libraries.find((one) => !holds.has(sha(one.bytes)));
        return lacking ? lacks(lacking) : { ok: true, value: { result: request.args, sealed: [] } };
    };
    const SITE = { "notes/amounts": MODULE, "tools/prove": PROVER.bytes, "range-proof/curve.v2": CURVE.bytes };

    it("fetches each library the vault says it lacks from the package the vault names, and hands the vault its bytes alone, one round a library", async () => {
        const h = made(calling([PROVER, CURVE]), { site: SITE });
        expect(await h.ask("notes", SUM)).toEqual({ method: "ok", value: { declined: 0, result: ARGS, sealed: [] } });
        expect(h.fetched).toEqual(["notes/client/sealed/amounts.wasm", "tools/client/sealed/prove.wasm", "range-proof/client/sealed/curve.v2.wasm"]);
        const request = { op: "ks/sealed-run", app: "notes", hash: b(HASH), method: "sum", records: [b(RECORD)], args: b(ARGS) };
        expect(h.asked).toEqual([request, { ...request, module: MODULE }, { ...request, libraries: [PROVER.bytes] }, { ...request, libraries: [CURVE.bytes] }]);
        expect(await h.ask("notes", SUM)).toMatchObject({ method: "ok" });
        expect(h.asked).toHaveLength(5);
        expect(h.fetched).toHaveLength(3);
    });

    it("hands the vault nothing of a library whose package's site has another build, or has none, and says which", async () => {
        const other = made(calling([PROVER]), { site: { ...SITE, "tools/prove": CURVE.bytes } });
        expect(String((await other.ask("notes", SUM))?.value)).toBe(`host: sealed_run: tools's sealed module prove is not the build that is named: its site has ${sha(CURVE.bytes)}, and ${sha(PROVER.bytes)} is named`);
        expect(other.asked).toHaveLength(2);
        const none = made(calling([PROVER]), { site: { "notes/amounts": MODULE } });
        expect(String((await none.ask("notes", SUM))?.value)).toBe("host: sealed_run: tools has no sealed module prove on its site (/client/sealed/prove.wasm)");
        expect(none.asked).toHaveLength(2);
    });

    it("stops where the vault lacks a library it was handed, or a fifth, and says the run did not happen", async () => {
        let rounds = 0;
        const never = made((request) => {
            if (++rounds > 20) throw new Error("asked without end");
            return request.module || request.libraries ? lacks(PROVER) : { ok: false, code: "invalid-input", detail: { reason: "module-needed" } };
        }, { site: SITE });
        const said = await never.ask("notes", SUM);
        expect(said?.method).toBe("error");
        expect(String(said?.value)).toBe("host: sealed_run: amounts calls the library prove of tools, which the vault did not take");
        expect(never.asked).toHaveLength(3);
        const five = Array.from({ length: 5 }, (_, i) => library("tools", `part${i}`, 10 + i));
        const many = made(calling(five), { site: { "notes/amounts": MODULE, ...Object.fromEntries(five.map((one) => [`tools/${one.module}`, one.bytes])) } });
        expect(String((await many.ask("notes", SUM))?.value)).toBe("host: sealed_run: amounts calls the library part4 of tools, which the vault did not take");
        expect(many.asked).toHaveLength(6);
        expect(many.fetched).toHaveLength(5);
    });

    it.each([
        ["a package that is no app's name", { package: "Tools" }],
        ["a module's name that is none", { module: "../prove" }],
        ["a hash that is none", { hash: "5e".repeat(31) }],
        ["no package", { package: undefined }],
    ])("fetches nothing for a library named with %s", async (_what, wrong) => {
        const h = made((request) => (request.module ? { ok: false, code: "invalid-input", detail: { reason: "library-needed", package: "tools", module: "prove", hash: sha(PROVER.bytes), ...wrong } } : { ok: false, code: "invalid-input", detail: { reason: "module-needed" } }), { site: SITE });
        expect(String((await h.ask("notes", SUM))?.value)).toBe("host: the vault's answer was not understood");
        expect(h.fetched).toEqual(["notes/client/sealed/amounts.wasm"]);
        expect(h.asked).toHaveLength(2);
    });

    it("does the same for a module another package publishes", async () => {
        const h = made(calling([CURVE]), { site: { ...SITE, "tools/prove": MODULE } });
        expect(await h.ask("notes", PROVE, SHARED)).toMatchObject({ method: "ok" });
        expect(h.fetched).toEqual(["tools/client/sealed/prove.wasm", "range-proof/client/sealed/curve.v2.wasm"]);
        expect(h.asked.map((request) => request.app)).toEqual(["notes", "notes", "notes"]);
    });
});
