// An action's packed arguments as names and values a person can read,
// from the schema the service PUBLISHES (`packages`: `/schema?service=`),
// which is also what `psibase` packs an action's arguments with.
//
// Nothing is decoded here: psio's JS reads the bytes against the schema
// (external/psio/js, the source the build fetches beside psio's C++), and
// the account name coding is the supervisor's. This file only says what is
// shown of each value.
import * as psio from "../../../external/psio/js/src/index";
import { accountName } from "../../user/CommonApi/common/packages/common-lib/src/account-number";
import { cidFromText, cidText } from "../../user/CommonApi/common/packages/common-lib/src/cid";

/** One argument: its name in the schema and its value as text. */
export type Argument = { name: string; value: string };

/** The arguments, or why they could not be shown. */
export type Arguments =
    | { shown: true; arguments: Argument[] }
    | { shown: false; why: string };

/** What a page knows of a service's published schema. */
export type PublishedSchema =
    | { state: "loading" }
    /** The `packages` service has none for it. */
    | { state: "none" }
    /** It could not be asked for. */
    | { state: "failed"; why: string }
    /** The I-JSON text of the service's schema. */
    | { state: "published"; text: string };

export const NO_SCHEMA = "The service publishes no schema, so its arguments cannot be read.";

// The text forms of the chain's own leaf types (psibase::schema_handlers;
// the same ids as the supervisor's table, Supervisor/ui/src/host/pql.ts):
// the first four are a record of one member on the wire; an amount, a
// volume, a tag and a transfer's number are their number; a decimal is a
// record of two members (its quantity, itself a record of one, and its
// precision).
// A whole number however psio hands it over: a bigint, a number, or the
// record of one member around either.
const numberOf = (value: unknown): bigint =>
    typeof value === "bigint"
        ? value
        : typeof value === "number"
          ? BigInt(value)
          : numberOf((value as { value: unknown }).value);
const refuse = (): never => {
    throw new Error("nothing is written here");
};
const handlers: psio.PsszCustomHandlers = {
    AccountNumber: {
        toText: (value) => accountName(numberOf(value)),
        fromText: refuse,
    },
    MethodNumber: {
        toText: (value) => psio.numberToMethod(numberOf(value)),
        fromText: refuse,
    },
    // A token's name (psio's coder of identifier names, not an account's);
    // a number that is no name's code (the text it decodes to does not
    // encode back to it; 0) as its number, `#<decimal digits>`.
    TokenName: {
        toText: (value) => {
            const number = numberOf(value);
            const text = psio.numberToName(number);
            return number !== 0n && psio.nameToNumber(text) === number
                ? text
                : `#${number}`;
        },
        fromText: refuse,
    },
    // A content id's text; bytes that are none, in hex.
    ContentId: {
        toText: (value) => {
            const bytes = (value as { bytes: Uint8Array }).bytes;
            const text = cidText(bytes);
            return cidFromText(text) ? text : psio.toHex(bytes);
        },
        fromText: refuse,
    },
    // The token ledger's numbers: their decimal digits, every one of them.
    Amount: { toText: (value) => numberOf(value).toString(), fromText: refuse },
    Volume: { toText: (value) => numberOf(value).toString(), fromText: refuse },
    Tag: { toText: (value) => numberOf(value).toString(), fromText: refuse },
    // A transfer's number (every one is above 2^53).
    Seq: { toText: (value) => numberOf(value).toString(), fromText: refuse },
    // An amount with its decimal places: the quantity written with exactly
    // `precision` digits after the point, and no point at 0 ("12.50" is
    // 1250 at 2; "0.0005" is 5 at 4). The text Rust's `Display` of
    // `Decimal` writes (rust/psibase/src/services/token_types/decimal.rs).
    Decimal: {
        toText: (value) => {
            const { quantity, precision } = value as {
                quantity: unknown;
                precision: unknown;
            };
            const places = Number(numberOf(precision));
            const written = numberOf(quantity).toString();
            if (places === 0) return written;
            const padded = written.padStart(places + 1, "0");
            return `${padded.slice(0, -places)}.${padded.slice(-places)}`;
        },
        fromText: refuse,
        // More than 8 places is no decimal: refused, in the words of
        // `Precision`'s own invariant, as Rust, C++ and the supervisor's
        // table refuse it. It is never shown as a number.
        check: (value) => {
            const places = numberOf((value as { precision: unknown }).precision);
            return places > 8n
                ? `Value ${places} outside allowed Precision range: 0 to 8`
                : undefined;
        },
    },
};

/** How many of a byte string's bytes are shown. */
export const BYTES_SHOWN = 16;

/** A byte string: its length and its first bytes, as hex. For display only. */
export const bytesWords = (bytes: Uint8Array): string => {
    const count = `${bytes.length} ${bytes.length === 1 ? "byte" : "bytes"}`;
    if (bytes.length === 0) return count;
    const head = Array.from(bytes.subarray(0, BYTES_SHOWN), (b) =>
        b.toString(16).padStart(2, "0"),
    ).join("");
    return `${count}: ${head}${bytes.length > BYTES_SHOWN ? "…" : ""}`;
};

const isRecord = (value: unknown): value is Record<string, unknown> =>
    typeof value === "object" &&
    value !== null &&
    !Array.isArray(value) &&
    !(value instanceof Uint8Array);

/**
 * `text` (the value as the schema writes it: an account as its name, a
 * number as a number) with every byte string in it replaced by its length
 * and first bytes. `value` is the same value decoded, which is where a byte
 * string can be told from text.
 */
const withBytesShort = (value: unknown, text: unknown): unknown => {
    if (value instanceof Uint8Array) return bytesWords(value);
    if (Array.isArray(value) && Array.isArray(text) && value.length === text.length)
        return text.map((item, i) => withBytesShort(value[i], item));
    if (isRecord(value) && isRecord(text))
        return Object.fromEntries(
            Object.entries(text).map(([name, item]) => [
                name,
                withBytesShort(value[name], item),
            ]),
        );
    return text;
};

/**
 * A value as a line of text: text and numbers as they are, a list in
 * brackets, a record as its members by name. A record whose only member is
 * `value` (an amount, which is a number in a record) is that value.
 */
const words = (value: unknown, inside = false): string => {
    if (typeof value === "string")
        return inside && (value === "" || /[,:[\]{}]|^\s|\s$/.test(value))
            ? JSON.stringify(value)
            : value;
    if (value === null || value === undefined) return "none";
    if (typeof value === "number" || typeof value === "boolean")
        return String(value);
    if (Array.isArray(value))
        return `[${value.map((item) => words(item, true)).join(", ")}]`;
    if (isRecord(value)) {
        const members = Object.entries(value);
        if (members.length === 1 && members[0][0] === "value")
            return words(members[0][1], inside);
        const line = members
            .map(([name, item]) => `${name}: ${words(item, true)}`)
            .join(", ");
        return inside ? `{${line}}` : line;
    }
    return JSON.stringify(value);
};

const hexBytes = (hex: string): Uint8Array | undefined => {
    if (!/^([0-9a-fA-F]{2})*$/.test(hex)) return undefined;
    const bytes = new Uint8Array(hex.length / 2);
    for (let i = 0; i < bytes.length; ++i)
        bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return bytes;
};

const said = (error: unknown) =>
    error instanceof Error ? error.message : String(error);

/** The arguments by name, each byte string in them as its length and first bytes; or why they could not be read. */
type Read =
    | { shown: true; record: Record<string, unknown> }
    | { shown: false; why: string };

const read = (
    schema: PublishedSchema,
    method: string,
    rawData: string,
): Read => {
    if (schema.state === "loading")
        return { shown: false, why: "The service's schema is being read." };
    if (schema.state === "none") return { shown: false, why: NO_SCHEMA };
    if (schema.state === "failed")
        return {
            shown: false,
            why: `The service's schema could not be read: ${schema.why}`,
        };
    const bytes = hexBytes(rawData);
    if (!bytes)
        return { shown: false, why: "The arguments are not bytes written as hex." };
    let type: psio.PsszType;
    try {
        const published = JSON.parse(schema.text) as {
            types?: unknown;
            actions?: Record<string, { params?: unknown } | undefined>;
        };
        // A METHOD TRAVELS AS ITS NUMBER, and the text of that number is in
        // lowercase (`publishaccount`), or `#` and digits for a name too
        // long to be spelled in it. The schema spells the name as the
        // service declared it (`publishAccount`). So the action is the one
        // whose name makes the same number. (What makes no number, 0, is
        // nobody's name.)
        const number = psio.methodToNumber(method);
        const name =
            number === 0n
                ? undefined
                : Object.keys(published.actions ?? {}).find(
                      (each) => psio.methodToNumber(each) === number,
                  );
        const action = name === undefined ? undefined : published.actions![name];
        if (!action?.params)
            return {
                shown: false,
                why: `The service's schema has no action "${method}".`,
            };
        const types = psio.PsszSchema.fromJson(
            JSON.stringify(published.types),
            "ijson",
            { handlers },
        );
        const params = psio.PsszSchema.meta()
            .type<psio.IrAnyType>("AnyType")
            .jsonToValue(JSON.stringify(action.params), "ijson");
        type = types.type(params);
    } catch (error) {
        return {
            shown: false,
            why: `The service's schema could not be read: ${said(error)}`,
        };
    }
    try {
        const value: unknown = type.decode(bytes);
        const text: unknown = JSON.parse(type.psszToJson(bytes));
        if (!isRecord(text))
            return {
                shown: false,
                why: `The schema's "${method}" does not name its arguments.`,
            };
        return {
            shown: true,
            record: withBytesShort(value, text) as Record<string, unknown>,
        };
    } catch (error) {
        return {
            shown: false,
            why: `The arguments do not read as the schema's "${method}": ${said(error)}`,
        };
    }
};

/**
 * The arguments of `method` packed in `rawData` (hex), read with the
 * service's published schema.
 */
export const readArguments = (
    schema: PublishedSchema,
    method: string,
    rawData: string,
): Arguments => {
    const got = read(schema, method, rawData);
    if (!got.shown) return got;
    return {
        shown: true,
        arguments: Object.entries(got.record).map(([name, item]) => ({
            name,
            value: item === "" ? '""' : words(item),
        })),
    };
};

/**
 * A record whose only member is `value` (an amount, which is a number in a
 * record on the wire) as that value, wherever it is: as `words` says it.
 */
const plain = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(plain);
    if (!isRecord(value)) return value;
    const members = Object.entries(value);
    if (members.length === 1 && members[0][0] === "value")
        return plain(members[0][1]);
    return Object.fromEntries(
        members.map(([name, item]) => [name, plain(item)]),
    );
};

/** The arguments as JSON text, or why they could not be shown. */
export type ArgumentsJson =
    | { shown: true; json: string }
    | { shown: false; why: string };

/**
 * The same reading as ONE JSON OBJECT, as text: each argument by its name
 * in the schema, with the value as the schema writes it (an account as its
 * name, a 64-bit number as its digits in a string), a record whose only
 * member is `value` as that value, and every byte string as its length and
 * first bytes. For display only: it is not the bytes, and it does not pack
 * back into them.
 */
export const readArgumentsJson = (
    schema: PublishedSchema,
    method: string,
    rawData: string,
): ArgumentsJson => {
    const got = read(schema, method, rawData);
    if (!got.shown) return got;
    // (Argument by argument: an action whose one argument is named `value` keeps its name.)
    return {
        shown: true,
        json: JSON.stringify(
            Object.fromEntries(
                Object.entries(got.record).map(([name, item]) => [
                    name,
                    plain(item),
                ]),
            ),
        ),
    };
};

/** A value longer than this is cut, with a press that shows all of it. */
export const LONG_VALUE = 80;

/** What is shown of a value before "Show all" is pressed. */
export const cut = (value: string): { text: string; cut: boolean } => {
    const chars = Array.from(value);
    return chars.length > LONG_VALUE
        ? { text: `${chars.slice(0, LONG_VALUE).join("")}…`, cut: true }
        : { text: value, cut: false };
};
