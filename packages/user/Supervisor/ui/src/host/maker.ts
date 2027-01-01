// `transaction-maker.wasm`, driven: the psibase library's maker of
// transactions (packages/user/Supervisor/transaction-maker), the SAME code a
// terminal client links natively. A transaction's header for a head, the
// budget its claims state, its id, the 32 bytes a key signs, the record that
// is pushed, an account's next sequence and what the node's answer to a push
// says are decided in there and nowhere in this package. What is left here is
// mechanics: write the question in, read the answer out.
//
// A transaction's parts cross as PACKED RECORDS (./transaction.ts declares
// them, as the crate does): one record in, one record out, by the module's
// entries `to_sign` and `signed`. The node's answer to a push is JSON text,
// so its reader alone is asked by name with JSON (`call`).
//
// The module holds no key and is shown no signature it could use: the host
// hands the 32 bytes to the vault and brings the proof back.
import type { Refusal } from "@psibase/common-lib";

import { type MadeToSign, type PackedAction, type PackedClaim, madeOf, packToPush, packToSign, pushedOf } from "./transaction";
import { compileResponse, inertWasi } from "./wasm-module";

/** Where Supervisor's own site serves the module. */
export const MAKER_PATH = "/transaction-maker.wasm";

/** One packed record in (a place from `alloc`, and its length), one out: (ptr << 32) | len, the module's until its next call. */
type Entry = (asked: number, askedLen: number) => bigint;
type Exports = {
    memory: WebAssembly.Memory;
    /** A wasm32-wasip1 library sets itself up here. */
    _initialize(): void;
    alloc(len: number): number;
    /** A packed `ToSign` in, a packed `MadeOrNot` out. */
    to_sign: Entry;
    /** A packed `ToPush` in, a packed `SignedOrNot` out. */
    signed: Entry;
    /** By name, JSON text in and out: `answered` and no other. */
    call(name: number, nameLen: number, json: number, jsonLen: number): bigint;
};

const unhex = (digits: string): Uint8Array => Uint8Array.from(digits.match(/../g) ?? [], (pair) => parseInt(pair, 16));

/** A transaction as it is signed. */
export type Made = MadeToSign;

/** What the node's answer to a push says of the transaction. */
export type Judged = {
    /** It is in a block. */
    applied: boolean;
    /** Otherwise: why not, for a person. */
    words: string | null;
    /** Which action failed, where the node said. */
    step: string | null;
    /** The node's refusal, where the answer is one. */
    refusal: Refusal | null;
    /** Set where the refusal is of the transaction's sequence: the account's last sequence as the node's words name it (0: they name none). */
    sequenceLast: number | null;
};

type RefusalSaid = Omit<Refusal, "trxId" | "bytes" | "actionIndex" | "service" | "method"> & {
    trxId: string;
    bytes: string;
    actionIndex: number | null;
    service: string | null;
    method: string | null;
};

export class Maker {
    private readonly encoder = new TextEncoder();
    private readonly decoder = new TextDecoder();

    private constructor(private readonly exports: Exports) {}

    /** `log`: told what the module writes, which is what a panic of it writes. */
    static async start(module: WebAssembly.Module, log: (line: string) => void = (line) => console.error(`transaction maker: ${line}`)): Promise<Maker> {
        // (The module is built for wasm32-wasip1, as every module that links the psibase library is: the imports of
        // Rust's standard library are the inert stand-ins a client plugin is given.)
        const made: { memory?: WebAssembly.Memory } = {};
        const exports = (await WebAssembly.instantiate(module, inertWasi(made, log))).exports as unknown as Exports;
        made.memory = exports.memory;
        exports._initialize();
        return new Maker(exports);
    }

    /** Writes `bytes` where the module takes them: a place it allocates, of exactly their length. */
    private put(bytes: Uint8Array): [number, number] {
        const at = this.exports.alloc(bytes.length);
        new Uint8Array(this.exports.memory.buffer, at, bytes.length).set(bytes);
        return [at, bytes.length];
    }

    /**
     * Where an answer of the module's stands, as the module says it in one number, (ptr << 32) | len: a VIEW of the
     * module's memory, good until its next call and no longer. The one place that number is taken apart.
     */
    private view(out: bigint): Uint8Array {
        return new Uint8Array(this.exports.memory.buffer, Number(out >> 32n), Number(out & 0xffff_ffffn));
    }

    /**
     * One packed record in, one out: the answer's bytes are a view (`view`). They are for a reader of
     * ./transaction.ts and nobody else: it reads them at once, and what it gives holds copies.
     */
    private ask(entry: Entry, asked: Uint8Array): Uint8Array {
        return this.view(entry(...this.put(asked)));
    }

    /** The answer a reader of ./transaction.ts found; the module's refusal is thrown in the module's own words. */
    private said<T>(answer: { ok: T } | { refused: string }): T {
        if ("refused" in answer) throw new Error(answer.refused);
        return answer.ok;
    }

    /** The module's one function by name (`answered`); its refusal is thrown in the module's own words. */
    private call<T>(name: string, asked: unknown): T {
        const text = this.decoder.decode(this.view(this.exports.call(...this.put(this.encoder.encode(name)), ...this.put(this.encoder.encode(JSON.stringify(asked))))));
        const said = JSON.parse(text) as { ok: T } | { error: string };
        if ("error" in said) throw new Error(said.error);
        return said.ok;
    }

    /**
     * The transaction of exactly `actions` and `claims` as it is signed for the head whose packed bytes the node
     * answered (`head`). `sequenced`: a sequenced transaction of the first sender, `kept` being the last sequence
     * this host signed for that account (null: none); null: a hash-mode transaction.
     * What is answered is THIS HOST'S OWN COPY (the reader's: `madeOf`): the module writes its next answer where this
     * one stood, and a send keeps its transaction while the vault signs and other sends are made.
     */
    toSign(head: Uint8Array, actions: readonly PackedAction[], claims: readonly PackedClaim[], sequenced: { kept: number | null } | null): Made {
        return this.said(madeOf(this.ask(this.exports.to_sign, packToSign(head, actions, claims, sequenced))));
    }

    /** The packed signed transaction as it is pushed: one proof for each claim, in the claims' order. This host's own copy, as `toSign`'s answer is. */
    signed(packed: Uint8Array, proofs: readonly Uint8Array[]): Uint8Array {
        return this.said(pushedOf(this.ask(this.exports.signed, packToPush(packed, proofs))));
    }

    /** What the node's answer (its status and its body as text) to a push that waits for its block says. Throws where the answer cannot be read. */
    answered(status: number, body: string): Judged {
        const said = this.call<Omit<Judged, "refusal"> & { refusal: RefusalSaid | null }>("answered", { status, body });
        const refusal = said.refusal;
        return {
            ...said,
            refusal: refusal && {
                cause: refusal.cause,
                trxId: unhex(refusal.trxId),
                ...(refusal.actionIndex === null ? {} : { actionIndex: refusal.actionIndex }),
                ...(refusal.service === null ? {} : { service: refusal.service }),
                ...(refusal.method === null ? {} : { method: refusal.method }),
                bytes: unhex(refusal.bytes),
                text: refusal.text,
            },
        };
    }
}

let maker: Promise<Maker> | undefined;

const fetched = async (): Promise<WebAssembly.Module> => {
    const answer = await fetch(MAKER_PATH);
    if (!answer.ok) throw new Error(`${MAKER_PATH} was answered with status ${answer.status}`);
    return compileResponse(answer);
};

/** The maker of this context: its module is asked for once. `module`: where a test has it from. */
export const loadMaker = (module: () => Promise<WebAssembly.Module> = fetched): Promise<Maker> => {
    const loading = (maker ??= module().then((compiled) => Maker.start(compiled)));
    // A load that failed is tried again by whoever asks next.
    loading.catch(() => maker === loading && (maker = undefined));
    return loading;
};
