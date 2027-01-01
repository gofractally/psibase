// @vitest-environment node
import { runInNewContext } from "node:vm";

import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { MAX_INPUT, MAX_MODULE, MAX_RECORDS, pack, unpack } from "./sealed/module";
import { fillRandom, serveRunner } from "./sealed/runner-core";
import { CALLS, RUN, libraryName, sealedModule } from "./sealed/wasm.testkit";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const OTHER_CHAIN = new Uint8Array(32).fill(8);
const hex = bytesToHex;
const text = (value: string) => hex(utf8ToBytes(value));

const browser = () => {
    const rows = new Map<string, unknown>();
    const idb = fakeIndexedDBOver(rows);
    return { rows, use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
};

const passkey = (secret: number, account: string, chain = CHAIN) => {
    const root = rootFrom(chain, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { key: vaultWrapKey(chain, root, n), p: vaultSecretOf(chain, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let store: typeof import("./store");
let answer: typeof import("./answer").answer;
let runners: { made: number; dropped: number; ports: MessagePort[] };

const load = async (own: boolean, chain = CHAIN) => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(chain))));
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    session = await import("./session");
    store = await import("./store");
    answer = (await import("./answer")).answer;
    const made = { made: 0, dropped: 0, ports: [] as MessagePort[] };
    runners?.ports.forEach((port) => port.close());
    runners = made;
    (await import("./sealed/runner-client")).setRunnerDoor({
        make: (port) => {
            made.made++;
            made.ports.push(port);
            serveRunner(port, fillRandom);
        },
        drop: () => void made.dropped++,
    });
};
beforeEach(() => load(true));
afterEach(() => runners.ports.forEach((port) => port.close()));

const open = (k: ReturnType<typeof passkey>, account: string, beforeTheSecretCameFromThePasskey = false) =>
    openVault(session, store, account, k.key, k.credentialId, { derived: beforeTheSecretCameFromThePasskey ? undefined : k.p, foundOwn: true });

type Said = { result: string; sealed: string[] };
const MODULE = sealedModule();
const HASH = hex(sha256(MODULE));
const ANOTHER = sealedModule({ onlyChangesTheHash: 1 });

/** (The message carries the hash, the records, the arguments and the answer as bytes; what is written and compared here is their hex: wire.testkit.ts.) */
const ks = (request: Record<string, unknown>, as = "host") => overWire<Said>((sent) => answer(as, "host", sent as never))(request);
const HASH_ALONE = null;
const run = (account: string, method: string, records: string[], args: string, module: Uint8Array | null = MODULE, hash?: string, app = "notes") =>
    ks({ op: "ks/sealed-run", account, app, hash: hash ?? hex(sha256(module ?? MODULE)), ...(module ? { module: module.slice() } : {}), method, records, args });
const refusal = (asked: Promise<unknown>) => asked.then(
    () => undefined,
    (e: { code?: string; detail?: Record<string, unknown> }) => ({ said: e.code, ...e.detail }),
);
const NOT_SEALED_HERE = (index: number) => ({ said: "invalid-input", reason: "not-sealed-here", index });

const sealedOf = async (account: string, what: string, module: Uint8Array | null = MODULE) => (await run(account, "wrap", [], text(what), module)).sealed[0];
const revealed = async (account: string, records: string[], module: Uint8Array | null = MODULE) => {
    const opened = unpack(hexToBytes((await run(account, "reveal", records, "", module)).result))!;
    return opened.records.map((record) => new TextDecoder().decode(unpack(record)!.rest));
};

describe("a sealed run", () => {
    beforeEach(async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
    });

    it("seals what the module says to seal, opens it for the same module, and answers the module's result as it is", async () => {
        const wrapped = await run("alice", "wrap", [], text("amount 250"));
        expect(wrapped.result).toBe("");
        expect(wrapped.sealed).toHaveLength(1);
        expect(wrapped.sealed[0]).not.toContain(text("amount 250"));
        expect(await revealed("alice", wrapped.sealed)).toEqual(["amount 250"]);
        const echoed = await run("alice", "echo", wrapped.sealed, text("public"));
        expect(echoed.result).toBe(text("public"));
        expect(echoed.sealed).toHaveLength(1);
        expect(echoed.sealed[0]).not.toBe(wrapped.sealed[0]);
        expect(await revealed("alice", echoed.sealed)).toEqual(["amount 250"]);
    });

    it("answers the result and the sealed bytes and nothing else", async () => {
        expect(Object.keys(await run("alice", "wrap", [], text("x"))).sort()).toEqual(["result", "sealed"]);
    });

    it("opens a list of records in one call, in their order", async () => {
        const records = [await sealedOf("alice", "one"), await sealedOf("alice", "two"), await sealedOf("alice", "three")];
        expect(await revealed("alice", records)).toEqual(["one", "two", "three"]);
        expect(await revealed("alice", [])).toEqual([]);
    });

    it("opens nothing for another module's bytes, whatever those bytes do", async () => {
        const record = await sealedOf("alice", "amount 250");
        expect(await refusal(run("alice", "reveal", [record], "", ANOTHER))).toEqual(NOT_SEALED_HERE(0));
        expect(await revealed("alice", [await sealedOf("alice", "its own", ANOTHER)], ANOTHER)).toEqual(["its own"]);
    });

    it("opens nothing for another app, though it runs the same bytes for the same account", async () => {
        const record = await sealedOf("alice", "amount 250");
        expect(await refusal(run("alice", "reveal", [record], "", MODULE, undefined, "chat"))).toEqual(NOT_SEALED_HERE(0));
        const theirs = (await run("alice", "wrap", [], text("chat's own"), MODULE, undefined, "chat")).sealed[0];
        expect(await refusal(run("alice", "reveal", [theirs], ""))).toEqual(NOT_SEALED_HERE(0));
        expect(await revealed("alice", [record])).toEqual(["amount 250"]);
    });

    it("refuses a request that names no app, before the vault is opened or a runner made", async () => {
        const noApp = ks({ op: "ks/sealed-run", account: "alice", hash: HASH, module: MODULE.slice(), method: "wrap", records: [], args: "" });
        expect(await refusal(noApp)).toEqual({ said: "invalid-input" });
        expect(runners.made).toBe(0);
    });

    it("opens nothing of another account's", async () => {
        const record = await sealedOf("alice", "amount 250");
        await open(passkey(0x2b, "bob"), "bob");
        expect(await refusal(run("bob", "reveal", [record], ""))).toEqual(NOT_SEALED_HERE(0));
    });

    it("opens nothing of the same account's on another network", async () => {
        const record = await sealedOf("alice", "amount 250");
        await load(true, OTHER_CHAIN);
        browser().use();
        await open(passkey(0x2a, "alice", OTHER_CHAIN), "alice");
        expect(await refusal(run("alice", "reveal", [record], ""))).toEqual(NOT_SEALED_HERE(0));
    });

    it("has the account and the network in the key itself: two vaults that held one secret would open nothing of each other's", async () => {
        const alice = passkey(0x2a, "alice");
        const record = await sealedOf("alice", "amount 250");
        const bob = passkey(0x2b, "bob");
        await openVault(session, store, "bob", bob.key, bob.credentialId, { derived: alice.p, foundOwn: true });
        expect(await refusal(run("bob", "reveal", [record], ""))).toEqual(NOT_SEALED_HERE(0));
        await load(true, OTHER_CHAIN);
        browser().use();
        const there = passkey(0x2a, "alice", OTHER_CHAIN);
        await openVault(session, store, "alice", there.key, there.credentialId, { derived: alice.p, foundOwn: true });
        expect(await refusal(run("alice", "reveal", [record], ""))).toEqual(NOT_SEALED_HERE(0));
    });

    it("opens nothing of a record that was changed, and says which record of the list it was", async () => {
        const [good, other] = [await sealedOf("alice", "one"), await sealedOf("alice", "two")];
        const changed = other.slice(0, -2) + (other.endsWith("00") ? "01" : "00");
        expect(await refusal(run("alice", "reveal", [good, changed], ""))).toEqual(NOT_SEALED_HERE(1));
        expect(await refusal(run("alice", "reveal", ["00"], ""))).toEqual(NOT_SEALED_HERE(0));
    });

    it("opens on another device what this one sealed, where the vault is the same passkey's", async () => {
        const record = await sealedOf("alice", "amount 250");
        await load(true);
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        expect(await revealed("alice", [record])).toEqual(["amount 250"]);
    });

    it("runs the bytes it is handed only as the module of their own hash", async () => {
        expect(await refusal(run("alice", "wrap", [], text("x"), ANOTHER, HASH))).toEqual({ said: "invalid-input", reason: "not-this-module" });
        expect(runners.made).toBe(0);
    });

    it("asks for a module's bytes once: after that the hash is enough, until the runner is gone", async () => {
        expect(await refusal(run("alice", "wrap", [], text("x"), HASH_ALONE))).toEqual({ said: "invalid-input", reason: "module-needed" });
        const record = await sealedOf("alice", "amount 250");
        expect(await revealed("alice", [record], HASH_ALONE)).toEqual(["amount 250"]);
        expect(runners.made).toBe(1);
        await ks({ op: "ks/left", app: "notes" });
        expect(runners.dropped).toBe(1);
        expect(await refusal(run("alice", "reveal", [record], "", HASH_ALONE))).toEqual({ said: "invalid-input", reason: "module-needed" });
    });

    it("refuses bytes that are no sealed module, and says a module's own refusal with its code", async () => {
        expect(await refusal(run("alice", "wrap", [], "", sealedModule({ imports: ["clock"] })))).toEqual({ said: "invalid-input", reason: "module-refused" });
        expect(await refusal(run("alice", "wrap", [], "", sealedModule({ run: RUN.declines(9) })))).toEqual({ said: "invalid-input", reason: "module-declined", code: 9 });
        expect(await refusal(run("alice", "wrap", [], "", sealedModule({ run: RUN.traps })))).toEqual({ said: "invalid-input", reason: "module-failed" });
        expect(await refusal(run("alice", "wrap", [], "", sealedModule({ run: RUN.answersNoList })))).toEqual({ said: "invalid-input", reason: "module-failed" });
    });

    it("is refused before the vault is opened where the request is not one", async () => {
        const record = await sealedOf("alice", "x");
        await store.lock(`${hex(CHAIN)}:alice`);
        const not = { said: "invalid-input" };
        expect(await refusal(run("alice", "Wrap", [], ""))).toEqual(not);
        expect(await refusal(run("alice", "wrap", Array(MAX_RECORDS + 1).fill(record), ""))).toEqual(not);
        expect(await refusal(run("alice", "wrap", [], "00".repeat(MAX_INPUT)))).toEqual(not);
        expect(await refusal(ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: HASH, module: Array.from(MODULE), method: "wrap", records: [], args: "" }))).toEqual(not);
        expect(await refusal(ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: HASH, module: new Uint8Array(), method: "wrap", records: [], args: "" }))).toEqual(not);
        // (A hash of another size, and a record and arguments that are no hex, are no text of the member: the door that
        // makes the message refuses them, wire.testkit.ts, and the vault is not asked.)
        const atTheDoor = { name: "TextRefusal", code: "invalid-input" };
        await expect(ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: "00", method: "wrap", records: [], args: "" })).rejects.toMatchObject(atTheDoor);
        await expect(run("alice", "wrap", ["xyz"], "")).rejects.toMatchObject(atTheDoor);
        await expect(run("alice", "wrap", [], "0")).rejects.toMatchObject(atTheDoor);
    });

    describe("A MODULE'S BYTES, AND A LIBRARY'S, ARE READ AS EVERY OTHER BYTE MEMBER IS", () => {
        /** How a request ended: `NOT REFUSED`, or the code and the words it was refused with. */
        const words = (asked: Promise<unknown>) =>
            asked.then(
                () => "NOT REFUSED",
                (e: { code?: string; message?: string }) => `${e.code}: ${e.message}`,
            );
        const withModule = (module: unknown) => ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: HASH, module, method: "wrap", records: [], args: text("x") });
        const withModuleAnd = (libraries: unknown) => ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: HASH, module: MODULE.slice(), libraries, method: "wrap", records: [], args: text("x") });
        const withLibrary = (library: unknown) => withModuleAnd([library]);
        /** The module's bytes in an array made in another realm, as a message's is that another window heard: `instanceof` says no of it. */
        const elsewhere = () => runInNewContext(`new Uint8Array(${JSON.stringify(Array.from(MODULE))})`) as Uint8Array;

        it("a module as text (its own hex), as a list of numbers, as a bare buffer and as nothing is refused in the reader's words, and no bytes are made of it", async () => {
            expect([await words(withModule(hex(MODULE))), await words(withModule(Array.from(MODULE))), await words(withModule(MODULE.slice().buffer)), await words(withModule(null))]).toEqual([
                "invalid-input: a module is text: it is sent as bytes",
                "invalid-input: a module is not bytes",
                "invalid-input: a module is an ArrayBuffer: it is sent as a Uint8Array",
                "invalid-input: a module is not bytes",
            ]);
        });

        it("a library the same", async () => {
            expect([await words(withLibrary(hex(MODULE))), await words(withLibrary(Array.from(MODULE))), await words(withLibrary(MODULE.slice().buffer)), await words(withLibrary(null))]).toEqual([
                "invalid-input: a library is text: it is sent as bytes",
                "invalid-input: a library is not bytes",
                "invalid-input: a library is an ArrayBuffer: it is sent as a Uint8Array",
                "invalid-input: a library is not bytes",
            ]);
        });

        it("a module of no bytes, and of a byte more than the most, is refused by its bound", async () => {
            const bound = `invalid-input: a module is 1 to ${MAX_MODULE} bytes`;
            expect([await words(withModule(new Uint8Array(0))), await words(withModule(new Uint8Array(MAX_MODULE + 1)))]).toEqual([bound, bound]);
        });

        it("a library of no bytes, and of a byte more than the most, is refused by the libraries' bound, as what is no list of them is", async () => {
            const bound = `invalid-input: the libraries are at most 4 modules of 1 to ${MAX_MODULE} bytes`;
            expect([await words(withLibrary(new Uint8Array(0))), await words(withLibrary(new Uint8Array(MAX_MODULE + 1))), await words(withModuleAnd(MODULE.slice()))]).toEqual([bound, bound, bound]);
        });

        it("A MODULE IN AN ARRAY OF ANOTHER WINDOW IS THE BYTES IT IS: it is run", async () => {
            const module = elsewhere();
            // THE FAULT: a reader that asks `instanceof`.
            expect([module instanceof Uint8Array, (await withModule(module)).sealed.length]).toEqual([false, 1]);
        });

        it("a library in an array of another window the same", async () => {
            const library = elsewhere();
            expect([library instanceof Uint8Array, (await withLibrary(library)).sealed.length]).toEqual([false, 1]);
        });
    });

    it("takes the opened input up to its most, the count and each record's length counted in", async () => {
        const roomy = sealedModule({ memory: [0x01, ...[0x80, 0x01], ...[0x80, 0x01]] });
        // ASKED AS THE MESSAGE CARRIES IT, bytes as bytes, and the result held as the bytes it is: no text is made of
        // an input at its most (its hex is eight million characters).
        /** How an echo of `args` ended: refused, and how; or its result's kind, its length, and whether one compare with `args` finds every byte the same. */
        const echo = (records: Uint8Array[], args: Uint8Array) =>
            (answer("host", "host", { op: "ks/sealed-run", account: "alice", app: "notes", hash: sha256(roomy), module: roomy.slice(), method: "echo", records: records.map((record) => record.slice()), args: args.slice() } as never) as Promise<{ result: unknown }>).then(
                ({ result }) => {
                    const kind = Object.prototype.toString.call(result);
                    const made = kind === "[object Uint8Array]" ? (result as Uint8Array) : new Uint8Array();
                    return { kind, length: made.length, same: Buffer.compare(made, args) === 0 };
                },
                (e: { code?: string; detail?: Record<string, unknown> }) => ({ said: e.code, ...e.detail }),
            );
        const whole = (bytes: Uint8Array) => ({ kind: "[object Uint8Array]", length: bytes.length, same: true });
        const input = (length: number) => new Uint8Array(length).fill(0x5a);
        const alone = input(MAX_INPUT - 4);
        expect(await echo([], alone)).toEqual(whole(alone));
        expect(await echo([], input(alone.length + 1))).toEqual({ said: "invalid-input" });
        const record = hexToBytes(await sealedOf("alice", "x".repeat(100), roomy));
        const beside = input(MAX_INPUT - 4 - (4 + pack([], new Uint8Array(100)).length));
        expect(await echo([record], beside)).toEqual(whole(beside));
        expect(await echo([record], input(beside.length + 1))).toEqual({ said: "invalid-input" });
    });
});

describe("who is answered a sealed run, and where", () => {
    it("only Supervisor's host: an app's own request is refused", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        expect(await refusal(ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: HASH, module: MODULE.slice(), method: "wrap", records: [], args: "" }, "notes"))).toEqual({ said: "invalid-input" });
        expect(runners.made).toBe(0);
    });

    it("a locked vault says so, runs nothing, and the runner is destroyed", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const record = await sealedOf("alice", "x");
        await store.lock(`${hex(CHAIN)}:alice`);
        expect(await refusal(run("alice", "reveal", [record], ""))).toMatchObject({ said: "locked" });
        expect([runners.made, runners.dropped]).toEqual([1, 1]);
    });

    it("a vault from before the secret came from the passkey says the passkey is needed", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice", true);
        expect(await refusal(run("alice", "wrap", [], text("x")))).toMatchObject({ said: "locked", passkey: true });
    });

    it("under another site's page in a browser that keeps this origin's storage apart, nothing is run", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await load(false);
        expect(await refusal(run("alice", "wrap", [], text("x")))).toMatchObject({ said: "not-here", partition: true });
        expect(runners.made).toBe(0);
    });

    it("signing out of the dock destroys the runner", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await sealedOf("alice", "x");
        await ks({ op: "ks/left", app: "home", account: "alice" });
        expect(runners.dropped).toBe(1);
    });
});

describe("a sealed run of a module that calls a library", () => {
    const LIBRARY = sealedModule({ onlyChangesTheHash: 77 });
    const LIBRARY_HASH = hex(sha256(LIBRARY));
    const CALLER = sealedModule({ imports: [{ library: libraryName(LIBRARY_HASH) }], run: CALLS.andAnswersWhatItSaid(0) });
    const LACKS = { said: "invalid-input", reason: "library-needed", package: "tools", module: "prove", hash: LIBRARY_HASH };
    const calling = (method: string, records: string[], args: string, more: Record<string, unknown> = {}) =>
        ks({ op: "ks/sealed-run", account: "alice", app: "notes", hash: hex(sha256(CALLER)), method, records, args, ...more });

    beforeEach(async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
    });

    it("says which library the runner lacks, takes its bytes in `libraries`, and seals and opens under the key of the module that was run", async () => {
        expect(await refusal(calling("wrap", [], text("amount 250")))).toEqual({ said: "invalid-input", reason: "module-needed" });
        expect(await refusal(calling("wrap", [], text("amount 250"), { module: CALLER.slice() }))).toEqual(LACKS);
        const wrapped = await calling("wrap", [], text("amount 250"), { libraries: [LIBRARY.slice()] });
        expect(wrapped.sealed).toHaveLength(1);
        const opened = unpack(hexToBytes((await calling("reveal", wrapped.sealed, "")).result))!;
        expect(opened.records.map((record) => new TextDecoder().decode(unpack(record)!.rest))).toEqual(["amount 250"]);
        expect(await refusal(calling("reveal", wrapped.sealed, "", { app: "chat" }))).toEqual(NOT_SEALED_HERE(0));
        expect(await refusal(run("alice", "reveal", wrapped.sealed, "", LIBRARY))).toEqual(NOT_SEALED_HERE(0));
    });

    it("keeps a library under the hash of its bytes made here: bytes that are not the library named leave it lacking", async () => {
        expect(await refusal(calling("wrap", [], "", { module: CALLER.slice(), libraries: [MODULE.slice(), ANOTHER.slice()] }))).toEqual(LACKS);
        expect(await refusal(calling("wrap", [], ""))).toEqual(LACKS);
        expect((await calling("wrap", [], "", { libraries: [ANOTHER.slice(), LIBRARY.slice()] })).sealed).toHaveLength(1);
    });

    it("refuses libraries that are not at most four modules of bytes, before the vault is opened or a runner made", async () => {
        const five = Array.from({ length: 5 }, () => LIBRARY.slice());
        for (const libraries of [five, [new Uint8Array(0)], ["00"], LIBRARY.slice(), [LIBRARY.slice(), null], "", { length: 0 }]) {
            await load(true);
            browser().use();
            expect(await refusal(calling("wrap", [], "", { module: CALLER.slice(), libraries }))).toEqual({ said: "invalid-input" });
            expect(runners.made).toBe(0);
        }
    });
});
