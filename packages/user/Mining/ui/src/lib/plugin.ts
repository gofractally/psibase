// The mining app's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. Between the page and the plugin bytes travel as hex
// text (every client plugin's do); `fromWire` / `toWire` are the one place
// that is done, and everywhere else in the page a hash, a header and a
// target are bytes.
import type { ClientPluginState } from "@psibase/common-lib";

type WireWork = {
    started: boolean;
    account: string;
    block_id: string;
    block_num: number;
    fresh_through: number;
    window: number;
    target: string;
    commitment: string;
    pot: number | string;
    precision: number;
    token_label: string;
    window_blocks: number;
    proof_blocks: number;
};

type WireProof = { header: string; state: "waiting" | "credited" | "gone"; amount: number | string };

/** What the account has earned and not claimed, as the plugin holds it (its `Earned`). */
export type WireEarned = { known: boolean; amount: number | string; token: number; precision: number; token_label: string; claiming: boolean };

export type Methods = {
    work: { args: Record<string, never>; result: WireWork };
    submit: { args: { header: string; block_id: string }; result: string };
    collect: { args: { headers: string[] }; result: WireProof[] };
    earned: { args: Record<string, never>; result: WireEarned };
    claim: { args: Record<string, never>; result: number | string };
};

export type Events = { earned_changed: { earned: WireEarned } };

export interface MiningPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

export const toWire = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export const fromWire = (text: string): Uint8Array => {
    const out = new Uint8Array(text.length / 2);
    for (let i = 0; i < out.length; i++) out[i] = parseInt(text.slice(2 * i, 2 * i + 2), 16);
    return out;
};

/** What to hash now, for the account signed in. */
export type Work = {
    started: boolean;
    account: string;
    blockId: Uint8Array;
    blockNum: number;
    freshThrough: number;
    window: number;
    target: Uint8Array;
    commitment: Uint8Array;
    pot: bigint;
    precision: number;
    tokenLabel: string;
    windowBlocks: number;
    proofBlocks: number;
};

export type Collected = { header: Uint8Array; state: "waiting" | "credited" | "gone"; amount: bigint };

export const readWork = async (plugin: MiningPlugin): Promise<Work> => {
    const w = await plugin.call("work", {});
    return {
        started: w.started,
        account: w.account,
        blockId: fromWire(w.block_id),
        blockNum: w.block_num,
        freshThrough: w.fresh_through,
        window: w.window,
        target: fromWire(w.target),
        commitment: fromWire(w.commitment),
        pot: BigInt(w.pot),
        precision: w.precision,
        tokenLabel: w.token_label,
        windowBlocks: w.window_blocks,
        proofBlocks: w.proof_blocks,
    };
};

/** Sends a found header; the header's hash. */
export const submit = async (plugin: MiningPlugin, header: Uint8Array, blockId: Uint8Array): Promise<Uint8Array> =>
    fromWire(await plugin.call("submit", { header: toWire(header), block_id: toWire(blockId) }));

export const collect = async (plugin: MiningPlugin, headers: Uint8Array[]): Promise<Collected[]> =>
    (await plugin.call("collect", { headers: headers.map(toWire) })).map((p) => ({ header: fromWire(p.header), state: p.state, amount: BigInt(p.amount) }));

/** A plugin's refusal, in its own words. */
export const why = (error: unknown): string => (error instanceof Error ? error.message : String(error));
