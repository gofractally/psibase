// EVERY PUSH OF THIS ORIGIN IS WRITTEN DOWN (host/signed-log.ts): a plugin's push, through the real request path.
// (That no file posts to `/push_transaction` without the log's two calls: host/signed-sites.test.ts.)
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dropHeld, heldNotes, notedNames, readNote, setFold } from "../host/signed-log";
import type { Supervisor } from "../supervisor";
import { REFUSED_PUSH } from "./errors";
import { PluginHost } from "./plugin-host";

type Answer = { status: number; text: string; type?: string } | "fails";

/** This origin's localStorage for a test. */
const storage = () => {
    const map = new Map<string, string>();
    return {
        get length() {
            return map.size;
        },
        key: (i: number) => [...map.keys()][i] ?? null,
        getItem: (key: string) => map.get(key) ?? null,
        setItem: (key: string, value: string) => void map.set(key, value),
        removeItem: (key: string) => void map.delete(key),
        clear: () => map.clear(),
    };
};

describe("a plugin's push is written down before it leaves, with what the node answers", () => {
    const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    /** What the node answers next, and what was in the log when the request left. */
    let answer: Answer;
    let notedWhenSent: number;
    let host: { sendRequest(req: unknown): { status: number } };
    /** The app the signer says the transaction being signed is for (supervisor.ts `sendingFor`); undefined: none is being signed. */
    let finishing = false;
    let sendingFor: { app: string; shell?: string; background?: true; words?: string } | undefined;
    const supervisor = {
        checkOutgoing: () => undefined,
        pushAnswered: () => undefined,
        parentOrigination: { app: "wallet", origin: "https://wallet.psibase.localhost" },
        sendingFor: () => sendingFor,
        takeFinishingPush: () => finishing,
    } as unknown as Supervisor;
    const push = (val: Uint8Array | string = Uint8Array.of(1, 2, 3)) => ({
        uri: "https://transact.psibase.localhost/push_transaction?wait_for=block",
        method: "POST",
        headers: [],
        body: { tag: "bytes", val },
    });

    beforeEach(() => {
        Object.defineProperty(globalThis, "localStorage", { value: storage(), configurable: true, writable: true });
        for (const [name] of heldNotes()) dropHeld(name);
        setFold(undefined);
        answer = { status: 200, text: "" };
        notedWhenSent = -1;
        finishing = false;
        sendingFor = { app: "wallet" };
        vi.stubGlobal(
            "XMLHttpRequest",
            class {
                status = 0;
                responseText = "";
                withCredentials = false;
                open() {}
                overrideMimeType() {}
                setRequestHeader() {}
                getAllResponseHeaders() {
                    return "content-type: application/json";
                }
                getResponseHeader() {
                    return "application/json";
                }
                send() {
                    notedWhenSent = notedNames().length;
                    if (answer === "fails") throw new Error("the network is gone");
                    this.status = answer.status;
                    this.responseText = answer.text;
                }
            },
        );
        host = new PluginHost(supervisor) as unknown as typeof host;
    });
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
        if (before) Object.defineProperty(globalThis, "localStorage", before);
        else delete (globalThis as { localStorage?: unknown }).localStorage;
    });

    it("rejects a raw push when there is no checked transaction", () => {
        sendingFor = undefined;
        expect(() => host.sendRequest(push())).toThrow(/Open the app in Home to submit a transaction/);
        expect(notedNames()).toEqual([]);
    });

    const theNote = () => {
        const names = notedNames();
        expect(names).toHaveLength(1);
        return readNote(names[0])!;
    };

    it("logs the old Transact plugin's final post under its page and closes the path afterwards", () => {
        sendingFor = undefined;
        finishing = true;
        answer = { status: 200, text: "{}" };
        expect(host.sendRequest(push()).status).toBe(200);
        expect(theNote()).toMatchObject({ path: "plugin", app: "wallet", size: 3 });
        finishing = false;
        expect(() => host.sendRequest(push())).toThrow(/Open the app in Home to submit a transaction/);
        expect(notedNames()).toHaveLength(1);
    });

    it("the note is there when the request leaves, names the app of the page, and then holds the node's word", () => {
        answer = { status: 200, text: JSON.stringify({ level: "block", outcome: "ok", id: "ab".repeat(32), block: { number: 41, id: "cd".repeat(32) } }) };
        expect(host.sendRequest(push()).status).toBe(200);
        expect(notedWhenSent).toBe(1);
        const note = theNote();
        expect(note).toMatchObject({ path: "plugin", app: "wallet", to: "https://transact.psibase.localhost", size: 3 });
        expect(atob(note.bytes!)).toBe("\x01\x02\x03");
        expect(note.answer).toMatchObject({ status: 200, level: "block", outcome: "ok", block: { number: 41 } });
    });
    it("A PAGE SHOWN INSIDE HOME: the note names the app the signer says the transaction is for, and Home as where it was shown, not Home as the app", () => {
        (supervisor as unknown as { parentOrigination: { app: string } }).parentOrigination.app = "home";
        sendingFor = { app: "appstore", shell: "home" };
        try {
            host.sendRequest(push());
            expect(theNote()).toMatchObject({ path: "plugin", app: "appstore", shell: "home" });
        } finally {
            (supervisor as unknown as { parentOrigination: { app: string } }).parentOrigination.app = "wallet";
        }
    });
    it("A TRANSACTION NO PAGE ASKED FOR (sent in the background): the note says so, with the words its host gave for it; one a page asked for says neither", () => {
        sendingFor = { app: "tokens", shell: "home", background: true, words: "burn what expired" };
        host.sendRequest(push());
        expect(theNote()).toMatchObject({ path: "plugin", app: "tokens", shell: "home", background: true, words: "burn what expired" });
        for (const [name] of heldNotes()) dropHeld(name);
        localStorage.clear();
        sendingFor = { app: "tokens" };
        host.sendRequest(push());
        const plain = theNote() as { background?: unknown; words?: unknown };
        expect(plain.background).toBeUndefined();
        expect(plain.words).toBeUndefined();
    });
    it("A REFUSED PUSH IS IN THE LOG: the plugin is given the refusal as before, and the note holds it", () => {
        vi.spyOn(console, "error").mockImplementation(() => undefined);
        answer = { status: 500, text: JSON.stringify({ cause: "service", text: "insufficient balance", error: { actionIndex: 0, service: "tokens", method: "transfer", bytes: "" } }) };
        let thrown: { code?: number } | undefined;
        try {
            host.sendRequest(push());
        } catch (e) {
            thrown = e as { code?: number };
        }
        expect(thrown?.code).toBe(REFUSED_PUSH);
        expect(theNote().answer).toMatchObject({ status: 500, error: "insufficient balance", cause: "service", action: { service: "tokens", method: "transfer" } });
    });
    it("a push that is never answered stays as it was written: sent, and no answer", () => {
        answer = "fails";
        expect(() => host.sendRequest(push())).toThrow();
        expect(notedWhenSent).toBe(1);
        expect(theNote().answer).toBeUndefined();
    });
    it("a body handed over as a binary string is noted as its bytes", () => {
        host.sendRequest(push("\x01\x02\xff"));
        expect(Array.from(atob(theNote().bytes!), (c) => c.charCodeAt(0))).toEqual([1, 2, 255]);
    });
    it("a request that is no push is not in the log", () => {
        host.sendRequest({ uri: "https://transact.psibase.localhost/common/tapos/head", method: "GET", headers: [] });
        host.sendRequest({ uri: "https://tokens.psibase.localhost/graphql", method: "POST", headers: [], body: { tag: "text", val: "{ a }" } });
        expect(notedNames()).toEqual([]);
    });
});
