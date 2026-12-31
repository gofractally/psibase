// HOW THE VAULT'S TESTS ASK THE KEY STORE (keystore.ts `KeyStoreOp`): the message carries bytes as bytes, and a test
// goes on writing and comparing them as the text it can read.
//
// A test writes a request with its bytes in lowercase hex and a child's number in decimal. `overWire` SENDS IT AS
// THE MESSAGE CARRIES IT (keystore-wire.ts `toWire`: every member the table names becomes a Uint8Array or a bigint)
// and hands the answer back with every byte in it as hex again, so that a compare of an answer as text sees every
// byte of it. Two things keep such a compare from passing on nothing:
//
//   - A member the table says is bytes, answered as ANYTHING ELSE (text, another size), THROWS here.
//   - Every typed array left in the answer, at any depth, in a member the table does not name, is made hex too: a
//     Uint8Array turned to JSON is a list of its indices, in which no hex is ever found.
//
// A TEXT THE DOOR REFUSES IS NOT SENT (keystore-wire.ts `toWire` throws): the test gets the door's refusal with its
// code, as the door's caller does, and the vault is never asked. What a test means THE VAULT to refuse (text where
// bytes belong, bytes of another size) it hands to the vault itself, not through this.
import { KS_FIELDS, fromWire, toWire, typedArrayKind } from "./keystore-wire";

type Ask = (request: Record<string, unknown>) => Promise<unknown>;

const hexOf = (bytes: ArrayLike<number | bigint>): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** Every typed array in `value`, at any depth, as hex text. */
export const asText = (value: unknown): unknown => {
    if (value === null || typeof value !== "object") return value;
    if (typedArrayKind(value) !== undefined) return hexOf(value as Uint8Array);
    if (Array.isArray(value)) return value.map(asText);
    return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, asText(member)]));
};

/** `ask`, with the request sent as the message carries it and the answer handed back as text. */
export const overWire =
    <T = unknown>(ask: Ask) =>
    async (request: Record<string, unknown>): Promise<T> => {
        const said = await ask(toWire(request));
        const op = String(request.op);
        const text = fromWire(op, said);
        const named = (KS_FIELDS as Record<string, { answer?: Record<string, unknown> }>)[op]?.answer ?? {};
        if (typeof said === "object" && said !== null)
            for (const name of Object.keys(named))
                if ((said as Record<string, unknown>)[name] !== undefined && (text as Record<string, unknown>)[name] === undefined) throw new Error(`${op}: the answer's \`${name}\` did not come as bytes of its size`);
        return asText(text) as T;
    };
