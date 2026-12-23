// GENERATED from the schema of the client plugin `till` (`clpsi describe till --typescript`).
// Do not edit: generate it again when the plugin's interface changes.

export type Sum = { unit: number; amount: number | `${bigint}`; back: number | `${bigint}`; fee_ppm: number; reference: Uint8Array | string; route: Uint8Array | string; note: string | null; exact: boolean };
export type Kept = { image: Uint8Array | string; id: Uint8Array | string; name: Uint8Array | string };

export type TillMethods = {
    pay: { args: { to: string; unit: number; amount: number | `${bigint}`; secret: Uint8Array | string | null }; result: Sum };
    sums: { args: { amounts: (number | `${bigint}`)[] }; result: Sum[] };
    keep: { args: { image: Uint8Array | string; id: Uint8Array | string; name: Uint8Array | string }; result: Kept };
    tag: { args: { tag: Uint8Array | string }; result: Uint8Array | string };
    all: { args: {}; result: number | `${bigint}` };
    none: { args: {}; result: null };
};

export type TillEvents = {
    paid: { amount: number | `${bigint}`; route: Uint8Array | string };
};
