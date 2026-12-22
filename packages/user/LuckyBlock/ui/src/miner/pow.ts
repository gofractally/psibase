// The byte protocol checked by the generated batch program. Both outer SHA-256 calls include
// the 49-byte replay-protected ticket; the final one also binds the result
// and the generated module's logical gas count.
const INPUT_DOMAIN = new TextEncoder().encode("psibase-wasm-pow/share-input/v1\0");
const FINAL_DOMAIN = new TextEncoder().encode("psibase-wasm-pow/share-final/v1\0");

export const TICKET_BYTES = 49;

export type PowExports = {
    run(input: bigint, fuel: number): bigint | Promise<bigint>;
    output_hi(): bigint;
    gas_used(): number;
    completed(): number;
    gas_limit(): number;
};

export type Candidate = { nonce: bigint; digest: Uint8Array; gas: number; low: bigint; high: bigint };

export const toHex = (bytes: Uint8Array): string => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

export const fromHex = (hex: string): Uint8Array => {
    if (hex.length % 2 !== 0 || !/^[0-9a-f]*$/i.test(hex)) throw new Error("invalid hex bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};

const hash = async (bytes: Uint8Array): Promise<Uint8Array> =>
    new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array(bytes)));

const nonceBytes = (nonce: bigint): Uint8Array => {
    const bytes = new Uint8Array(8);
    new DataView(bytes.buffer).setBigUint64(0, BigInt.asUintN(64, nonce), true);
    return bytes;
};

export const leadingZeroBits = (digest: Uint8Array): number => {
    let bits = 0;
    for (const byte of digest) {
        if (byte === 0) {
            bits += 8;
            continue;
        }
        for (let bit = 7; bit >= 0; bit--) {
            if ((byte & (1 << bit)) !== 0) return bits;
            bits++;
        }
    }
    return bits;
};

export const evaluate = async (module: PowExports, ticket: Uint8Array, nonce: bigint): Promise<Candidate> => {
    if (ticket.length !== TICKET_BYTES) throw new Error("a work ticket is 49 bytes");
    const nonceLE = nonceBytes(nonce);
    const inputBytes = new Uint8Array(INPUT_DOMAIN.length + TICKET_BYTES + 8);
    inputBytes.set(INPUT_DOMAIN);
    inputBytes.set(ticket, INPUT_DOMAIN.length);
    inputBytes.set(nonceLE, INPUT_DOMAIN.length + TICKET_BYTES);
    const inputDigest = await hash(inputBytes);
    const input = new DataView(inputDigest.buffer, inputDigest.byteOffset, 32).getBigInt64(24, true);

    const fuel = module.gas_limit();
    if (!Number.isInteger(fuel) || fuel <= 0) throw new Error("invalid work gas limit");
    const low = await module.run(input, fuel);
    const high = module.output_hi();
    const gas = module.gas_used() >>> 0;
    if (module.completed() !== 1 || gas === 0 || gas > fuel) throw new Error("generated work did not complete");

    const finalBytes = new Uint8Array(FINAL_DOMAIN.length + TICKET_BYTES + 8 + 8 + 8 + 4);
    finalBytes.set(FINAL_DOMAIN);
    let at = FINAL_DOMAIN.length;
    finalBytes.set(ticket, at);
    at += TICKET_BYTES;
    finalBytes.set(nonceLE, at);
    at += 8;
    const view = new DataView(finalBytes.buffer);
    view.setBigUint64(at, BigInt.asUintN(64, low), true);
    at += 8;
    view.setBigUint64(at, BigInt.asUintN(64, high), true);
    at += 8;
    view.setUint32(at, gas, true);
    return { nonce, digest: await hash(finalBytes), gas, low, high };
};
