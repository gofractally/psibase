import type { ClientPluginState, LiveItem } from "@psibase/common-lib";

// Mirrors the numbers of ../../client-plugin/api/src/lib.rs: the kinds, a vote, an outcome.
export const KIND = {
    ADMIT: 0,
    REMOVE: 1,
    SET: 2,
    MAX_PRODUCERS: 3,
    SNAPSHOT_INTERVAL: 4,
    UPGRADE: 5,
    GO_BACK: 6,
    MAX_BLOCK_SIZE: 7,
    MAX_CALL_DEPTH: 8,
    MAX_SERVICES: 9,
    MAX_UI_EVENTS: 10,
    FREEZE: 11,
    UNFREEZE: 12,
} as const;

export const VOTE = { NONE: 0, YES: 1, NO: 2 } as const;

export const OUTCOME = { APPLIED: 1, REFUSED: 2, EXPIRED: 3, WITHDRAWN: 4, VOID: 5 } as const;

export type Says = { peer: string; operator: string; country: string; site: string; contact: string; software: string };

export type KeyRead = { key_verifier: Uint8Array | string; key_id: Uint8Array | string };

export type Methods = {
    offer: { args: { endpoint: string; peer: string; text: string }; result: KeyRead };
    keep: { args: { endpoint: string; key_verifier: Uint8Array; key: Uint8Array; says: Says }; result: null };
    leave: { args: Record<string, never>; result: null };
    take_key: { args: Record<string, never>; result: null };
    propose_account: { args: { kind: number; account: string }; result: number | null };
    propose_number: { args: { kind: number; value: number }; result: number | null };
    propose_set: { args: { bft: boolean; producers: string[] }; result: number | null };
    propose_upgrade: { args: { release: Uint8Array }; result: number | null };
    vote: { args: { id: number; vote: number }; result: null };
    withdraw: { args: { id: number }; result: null };
};

export type { LiveItem };

export interface ProducersPlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

export interface HomeHooks {
    askSignIn(): void;
    onPlace(handler: (path: string) => void): () => void;
}

export const bytesOf = (answered: Uint8Array | string | null | undefined): Uint8Array => {
    if (answered instanceof Uint8Array) return answered;
    if (typeof answered !== "string") return new Uint8Array();
    return Uint8Array.from(answered.match(/[0-9a-fA-F]{2}/g) ?? [], (pair) => parseInt(pair, 16));
};
