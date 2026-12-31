// @vitest-environment node
// WHAT THE VAULT'S WORKER POSTS TO THE FRAME'S PAGE (worker.ts): the answer to a request is walked whole before it is
// posted (keystore-wire.ts `forPost`), and no request is left without an answer.
//
// worker.ts is the worker's own script: loading it takes up the worker's messages. Here it is loaded with a stand-in
// for what a browser gives a worker (`self`), whose `postMessage` REFUSES AS A BROWSER DOES what cannot be copied
// (`structuredClone`: the copy a post makes) and writes down what it was handed. What the vault answers a request
// with (answer.ts) is a stand-in that a test sets: the vault itself is run in the other tests of this folder.
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { VaultError } from "./core";

const vault = vi.hoisted(() => ({ answers: async (): Promise<unknown> => ({}) }));
vi.mock("./answer", () => ({ answer: () => vault.answers() }));

/** Everything the worker's `postMessage` was handed and took, each time. */
let posted: unknown[][];
const worker: { onmessage?: (event: { data: unknown }) => void; postMessage: (...handed: unknown[]) => void } = {
    postMessage: (...handed) => {
        structuredClone(handed[0]);
        posted.push(handed);
    },
};

beforeAll(async () => {
    posted = [];
    vi.stubGlobal("self", worker);
    await import("./worker");
});
afterAll(() => vi.unstubAllGlobals());
beforeEach(() => {
    posted = [];
});

/** A request handed to the worker as the frame's page hands one, and everything the worker posted for it. */
const asked = async (id: string): Promise<unknown[][]> => {
    worker.onmessage!({ data: { id, service: "host", account: "bob", request: { op: "ks/sign" } } });
    // (The stand-in's answer is there at once: after one turn of the loop the worker has posted, or will not.)
    await new Promise((turn) => setImmediate(turn));
    return posted;
};

/** What stands here for a secret that lies beside an answer in one buffer. */
const SECRET = [0x5e, 0xc2, 0xe7, 0x5e, 0xc2, 0xe7, 0x5e, 0xc2];
/** `length` bytes of `fill`, in an array of their own. */
const alone = (length: number, fill: number) => new Uint8Array(length).fill(fill);
/** The same bytes as an array that is a window onto a larger buffer, the secret before them and after. */
const cutOut = (length: number, fill: number) => {
    const whole = new Uint8Array(SECRET.length + length + SECRET.length);
    whole.set(SECRET, 0);
    whole.fill(fill, SECRET.length, SECRET.length + length);
    whole.set(SECRET, SECRET.length + length);
    return whole.subarray(SECRET.length, SECRET.length + length);
};
/** Every typed array in `value`, at any depth. */
const arraysIn = (value: unknown): Uint8Array[] => {
    if (ArrayBuffer.isView(value)) return [value as Uint8Array];
    if (value === null || typeof value !== "object") return [];
    return (Array.isArray(value) ? value : Object.values(value)).flatMap(arraysIn);
};
/** The sizes of the buffers the typed arrays of a posted message are windows onto. */
const buffersOf = (message: unknown) => arraysIn(message).map((array) => array.buffer.byteLength);

describe("WHAT THE WORKER POSTS TO THE FRAME'S PAGE: every typed array in it has a buffer of its own, of exactly its size", () => {
    it("AN ANSWER WITH ITS BYTES CUT OUT OF A LARGER BUFFER leaves with the same bytes and nothing of the rest of those buffers; the post is handed the message and nothing else", async () => {
        vault.answers = async () => ({ signature: cutOut(64, 1), more: [{ deeper: cutOut(5, 2) }] });
        const all = await asked("1");
        expect(all).toEqual([[{ id: "1", ok: true, value: { signature: alone(64, 1), more: [{ deeper: alone(5, 2) }] } }]]);
        expect(buffersOf(all[0][0])).toEqual([64, 5]);
    });

    it("WHAT A REFUSAL CARRIES BESIDE ITS WORDS leaves the same way, with the refusal's own code", async () => {
        vault.answers = async () => {
            throw new VaultError("invalid-input", "refused", { index: 1, beside: [cutOut(7, 5)] });
        };
        const all = await asked("2");
        expect(all).toEqual([[{ id: "2", ok: false, code: "invalid-input", message: "refused", detail: { index: 1, beside: [alone(7, 5)] } }]]);
        expect(buffersOf(all[0][0])).toEqual([7]);
    });
});

describe("AN ANSWER THAT CANNOT BE POSTED is answered `failed` by the request's id, in words: the one who asked is not left waiting", () => {
    const REFUSED_BY_THE_WALK: [string, () => unknown][] = [
        ["an ArrayBuffer", () => cutOut(4, 1).buffer],
        ["a DataView", () => new DataView(cutOut(4, 1).buffer, SECRET.length, 4)],
    ];
    it.each(REFUSED_BY_THE_WALK)("%s anywhere in an answer: nothing of the answer is posted, and the words name the member", async (what, make) => {
        vault.answers = async () => ({ signature: alone(64, 1), later: [{ bytes: make() }] });
        expect(await asked("3")).toEqual([[{ id: "3", ok: false, code: "failed", message: `the message.value.later[0].bytes is ${what}: bytes are posted as a Uint8Array of their own size, and nothing was posted` }]]);
    });

    const REFUSED_BY_THE_BROWSER: [string, () => unknown][] = [
        ["a function", () => () => "what a function holds"],
        ["a symbol", () => Symbol("what a symbol is named")],
    ];
    it.each(REFUSED_BY_THE_BROWSER)("%s anywhere in an answer, which the walk lets through and a browser refuses to copy: the same, in words that repeat nothing of the answer", async (_what, make) => {
        vault.answers = async () => ({ signature: alone(64, 1), later: [{ made: make() }] });
        expect(await asked("4")).toEqual([[{ id: "4", ok: false, code: "failed", message: "the message cannot be copied to another window, and nothing was posted" }]]);
    });
});
