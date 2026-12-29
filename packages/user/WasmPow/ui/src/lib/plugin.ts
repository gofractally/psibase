import type { ClientPluginState } from "@psibase/common-lib";

export type Work = {
    active: boolean;
    account: string;
    ticket: string;
    seed: string;
    difficulty: number;
    round: string;
    expires_at: string;
    epoch: string;
    target_shares_per_block: number;
    token: number;
    owner_sequence: string;
    block_num: number;
};

export type Reward = {
    available: boolean;
    epoch: string;
    /** Account reward weight in units of 1/10,000 of a share. */
    shares: string;
    /** Epoch reward weight in units of 1/10,000 of a share. */
    total_shares: string;
    closed: boolean;
    claimed: boolean;
    claimable_units: string;
    token: number;
};

export type Methods = {
    work: { args: Record<string, never>; result: Work };
    tick: { args: Record<string, never>; result: void };
    submit: { args: { ticket: string; nonce: string; digest: string }; result: string };
    submit_batch: { args: { ticket: string; nonces: string[]; digests: string[] }; result: string };
    reward: { args: { epoch: string }; result: Reward };
    claim: { args: { epoch: string }; result: string };
};

export type Events = Record<string, never>;

export interface WasmPowPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

export const why = (error: unknown): string => error instanceof Error ? error.message : String(error);
