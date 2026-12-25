// THE PAGE'S MINER MODULE (this site's /miner.wasm: packages/user/PowerPlay/miner) as a background
// thread uses it.
//
// The module makes a round's program from the round's seed, with the code the mining service makes it
// with on chain. This file compares what was made with what the round says its program is (the hash of
// the program AS THE CHAIN STORES IT: in one stream, not compressed; ./code.ts), compiles it,
// and starts the module once more with the program's two functions as its imports. From then on a run
// of tries is one call into WebAssembly: the two hashes of a try and the round's program, with no
// JavaScript between them.
//
// Nothing here decides what a win is worth or whether it is taken: the mining service checks every win
// by calling the round's installed program.

import { codeNotCompressed } from "./code";

export const SEED_BYTES = 32;
/** The round's seed (32), its difficulty (1), and the account's number, least significant byte first (8). */
export const TICKET_BYTES = 41;
/** One result of the module: a nonce, least significant byte first (8), and its digest (32). */
const RESULT_BYTES = 40;
/** The wins one run keeps. */
export const MAX_WINS = 16;

export const NOT_THE_ROUNDS = "The mining program made here is not this round's. Reload PoWer Play.";

type MinerExports = {
    memory: WebAssembly.Memory;
    seed(): number;
    make(): number;
    program(): number;
    ticket(): number;
    search(first: bigint, tries: number): number;
    found(): number;
    results(): number;
};

type RoundExports = { run(input: bigint): bigint; output_hi(): bigint };

export type Found = { nonce: bigint; digest: Uint8Array };
/** A run of tries: the nonces tried, the smallest digest among them, and the wins kept, ascending by nonce. */
export type Run = { tried: number; best: Found; wins: Found[] };
export type Engine = { search(ticket: Uint8Array, first: bigint, tries: number): Run };

const noRound = () => {
    throw new Error("No round's program is loaded.");
};

// (Read anew after every call: the module's memory may have grown, and the old view with it gone.)
const bytesAt = (wasm: MinerExports, at: number, length: number) => {
    const memory = wasm.memory.buffer;
    if (!Number.isInteger(at) || at < 0 || at + length > memory.byteLength) throw new Error("The miner named a place outside its memory.");
    return new Uint8Array(memory, at, length);
};

/** The program of the round with this seed, as the module makes it. */
export async function programOf(miner: WebAssembly.Module, seed: Uint8Array): Promise<Uint8Array<ArrayBuffer>> {
    if (seed.length !== SEED_BYTES) throw new Error("A round's seed is 32 bytes.");
    const maker = (await WebAssembly.instantiate(miner, { round: { run: noRound, output_hi: noRound } })).exports as unknown as MinerExports;
    bytesAt(maker, maker.seed(), SEED_BYTES).set(seed);
    const length = maker.make();
    return bytesAt(maker, maker.program(), length).slice();
}

/**
 * The miner for one round. `expected` is the round's `program` as the chain says it: the SHA-256 of the
 * round's program as the chain stores it, which is the program in one stream, not compressed, and NOT
 * the hash of the module itself. A program that is not that one is not run. (A local spin has no round
 * and gives none.)
 */
export async function engineFor(miner: WebAssembly.Module, seed: Uint8Array, expected?: Uint8Array): Promise<Engine> {
    const program = await programOf(miner, seed);
    if (expected) {
        const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", codeNotCompressed(program)));
        if (hash.length !== expected.length || hash.some((byte, at) => byte !== expected[at])) throw new Error(NOT_THE_ROUNDS);
    }
    const compiled = await WebAssembly.compile(program);
    // A round's program is a function: it is given one thing to import and uses it only for a chain's call.
    const imports = WebAssembly.Module.imports(compiled);
    if (imports.length !== 1 || imports[0].module !== "env" || imports[0].name !== "setRetval" || imports[0].kind !== "function")
        throw new Error("The round's program asks for more than a round's program may.");
    const round = (await WebAssembly.instantiate(compiled, { env: { setRetval: () => {} } })).exports as unknown as RoundExports;
    const wasm = (await WebAssembly.instantiate(miner, { round: { run: round.run, output_hi: round.output_hi } })).exports as unknown as MinerExports;
    return {
        search(ticket, first, tries) {
            if (ticket.length !== TICKET_BYTES) throw new Error("A ticket is 41 bytes.");
            bytesAt(wasm, wasm.ticket(), TICKET_BYTES).set(ticket);
            const tried = wasm.search(BigInt.asUintN(64, first), tries >>> 0);
            const found = wasm.found();
            if (found > MAX_WINS) throw new Error("The miner kept more wins than a run keeps.");
            const results = bytesAt(wasm, wasm.results(), RESULT_BYTES * (1 + found)).slice();
            const view = new DataView(results.buffer);
            const entry = (at: number): Found => ({
                nonce: view.getBigUint64(at * RESULT_BYTES, true),
                digest: results.subarray(at * RESULT_BYTES + 8, (at + 1) * RESULT_BYTES),
            });
            return { tried, best: entry(0), wins: Array.from({ length: found }, (_, at) => entry(at + 1)) };
        },
    };
}
