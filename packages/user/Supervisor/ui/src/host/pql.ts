// GraphQL text to pql, in the host: the one place in the browser where a
// query's text is compiled, for every app.
//
// A plugin asks its own service in GraphQL text and reads a GraphQL answer
// (JSON); neither it nor the plugin library knows of pql. A service that
// publishes a pql schema (`GET /pql-schema`) parses no text: this host
// compiles the text against that schema, POSTs the compiled query to the
// service's `/pql`, and writes the pssz answer as the JSON a GraphQL answer
// is. A service that publishes none is sent the text at `/graphql`, as it
// always was.
//
// A PUBLISHED SCHEMA IS NOT A PROMISE THAT IT HOLDS EVERY FIELD. A service
// on its way from text to pql answers both doors, and its pql schema may
// lack fields its own `/graphql` has (Tokens, before it was pql only:
// `history`, `tokenHistory` and `accepted` were text only). So a text that
// does not compile against the schema the service publishes NOW is not
// refused here: it is sent as text to `/graphql`, which is the service's own
// door where it has one, and otherwise the node's (which compiles it and
// says, in the compiler's words, why it does not). Only where there is no
// text door at all is the refusal this host's. (Seen 2026-12-10: the
// Wallet's Activity read "Your history could not be loaded" for every
// account, with no request sent.)
//
// Which of the two a service is, is asked ONCE per service for as long as
// the host lives: a service with a schema costs no failed request, one
// without costs one GET that is answered "not found". The schema is kept,
// and fetched again only when the service says a query was compiled for
// other field definitions than it has, or a text does not compile against a
// schema held from before; then the query is compiled and sent again, once.
//
// The compiler, the request's bytes and the reading of the answer are
// psio's (external/psio/js: pql.ts); nothing of pql is written here. The
// terminal's host does the same with psio's Rust (rust/psicl/src/pql.rs),
// and pql-fixture.json holds what that one sends and reads.
import { methodName, methodNumber } from "../method-number";
import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { accountResolver, namesQuery } from "../../../../../shared-ui/lib/account-resolver";
import { cidFromText, cidText } from "../../../../CommonApi/common/packages/common-lib/src/cid";
import { PQL } from "./door";
import { viewDirectory } from "./view-accounts";
import { failure } from "./events";
import { failedAsRequest } from "./failure";
import type { Stamped } from "./host";

export const GRAPHQL = "application/graphql";

/** The service's answer to a compiled query that was made for other field definitions than it has. */
const otherSchema = (answer: Uint8Array) => answer.length === 1 && answer[0] === 2;
const OTHER_DEFINITIONS = "the service refused the query as compiled for other field definitions than the ones it publishes";

// The text forms of the chain's own leaf types: without them an account's
// name cannot be written as an argument, and a token's name or an icon's
// content id is read as the record under it and not as its text. THE SAME
// IDS, WITH THE SAME TEXTS, as Rust `psibase::schema_handlers()`
// (rust/psibase/src/schema.rs) and C++ `psibase::psibase_types()`
// (libraries/psibase/common/src/schema.cpp): a type added there is added
// here.
// The first four are a record of one member on the wire; an amount, a volume,
// a tag and a transfer's number are their number; a decimal is a record of
// two members (its quantity, itself a record of one, and its precision).
// A whole number however psio hands it over: a bigint, a number, or the record of one member around either.
const numberOf = (value: unknown): bigint =>
    typeof value === "bigint" ? value : typeof value === "number" ? BigInt(value) : numberOf((value as { value: unknown }).value);
const bytesOf = (value: unknown): Uint8Array => (value instanceof Uint8Array ? value : (value as { bytes: Uint8Array }).bytes);
// A number of the token ledger: its DECIMAL DIGITS IN A STRING, always (a JSON number does not hold 64
// bits, still less 128), read from the digits of a number written once and from nothing else: no sign,
// no space, no leading zero but "0" itself. (More than the type holds is refused by the writer of the
// integer under it; pql.test.ts holds 2^64 and 2^128.)
const PLAIN_DIGITS = /^(0|[1-9][0-9]*)$/;
const digits = (what: string): psio.PsszCustomHandler => ({
    toText: (value) => BigInt(value as bigint | number).toString(),
    fromText: (text) => {
        if (!PLAIN_DIGITS.test(text)) throw new Error(`"${text}" is not ${what}`);
        return BigInt(text);
    },
});
// An amount with its decimal places (`Decimal`: a quantity, and how many of the quantity's digits are
// decimal places, 0 to 8). ITS TEXT IS RUST'S: `Display` writes it and `FromStr` reads it
// (rust/psibase/src/services/token_types/decimal.rs, with `Quantity::from_str` beside it); C++
// `Decimal::str` and `Decimal::parse` are the same rule.
// Written: the quantity with exactly `precision` digits after the point, and no point at 0 ("12.50" is
// 1250 at 2; "0.0005" is 5 at 4; "7" is 7 at 0).
// Read: digits with at most one point and at least one digit. The digits after the point ARE the precision
// ("12.5" and "12.50" are two values), at most 8 of them. A missing whole part (".5"), a trailing point
// ("5.") and leading zeros are read, as Rust reads them; a sign, a space, an exponent and a ninth place
// are no value. Nor is a quantity above 2^64 - 1.
const DECIMAL_PLACES_MOST = 8;
const QUANTITY_MOST = 2n ** 64n - 1n;
const DECIMAL_TEXT = /^[0-9]*(\.[0-9]*)?$/;
/** The words of `Precision`'s own invariant, in Rust and in C++. */
const placesOutOfRange = (places: bigint): string => `Value ${places} outside allowed Precision range: 0 to ${DECIMAL_PLACES_MOST}`;
const decimalParts = (value: unknown): { quantity: bigint; places: bigint } => {
    const { quantity, precision } = value as { quantity: unknown; precision: unknown };
    return { quantity: numberOf(quantity), places: numberOf(precision) };
};
const decimalText = (value: unknown): string => {
    const { quantity, places } = decimalParts(value);
    const count = Number(places);
    const written = quantity.toString();
    if (count === 0) return written;
    const padded = written.padStart(count + 1, "0");
    return `${padded.slice(0, -count)}.${padded.slice(-count)}`;
};
const decimalOf = (text: string): { quantity: { value: bigint }; precision: number } => {
    if (!DECIMAL_TEXT.test(text) || !/[0-9]/.test(text)) throw new Error(`"${text}" is not a decimal number`);
    const [whole, fraction = ""] = text.split(".");
    // Refused HERE, before ten is raised to the number of places: a text with a million digits after the
    // point costs nothing. (The table's `check` would refuse the value too, after that work. What a reader
    // is told is the same as for any text that is no value: psio says its own sentence for whatever a
    // `fromText` throws.)
    if (fraction.length > DECIMAL_PLACES_MOST) throw new Error(placesOutOfRange(BigInt(fraction.length)));
    const quantity = BigInt(whole || "0") * 10n ** BigInt(fraction.length) + BigInt(fraction || "0");
    // More than a quantity holds is refused HERE too, as text that is no value. Left to the packing it
    // is refused all the same, but in other words than Rust and C++ give for it.
    if (quantity > QUANTITY_MOST) throw new Error(`"${text}" is more than a quantity holds`);
    return { quantity: { value: quantity }, precision: fraction.length };
};
const HASH_DIGITS = /^[0-9a-fA-F]{64}$/;
/** A token name's text: the name where the number is a name's code; else the number, `#<decimal digits>`. */
const tokenNameText = (number: bigint): string => {
    const text = psio.numberToName(number);
    return number !== 0n && psio.nameToNumber(text) === number ? text : `#${number}`;
};
export const leafTypes: psio.PsszCustomHandlers = {
    AccountNumber: {
        toText: (value) => accountName(numberOf(value)),
        fromText: (text) => {
            const number = accountNumberFromString(text);
            if (number === 0n && text !== "") throw new Error(`"${text}" is not an account's name`);
            return { value: number };
        },
    },
    MethodNumber: {
        toText: (value) => methodName(numberOf(value)),
        fromText: (text) => ({ value: methodNumber(text) }),
    },
    // A token's name (psio's coder of identifier names, NOT an account's): its text, read strictly.
    // A NUMBER THAT IS NO NAME'S CODE (the text it decodes to does not encode back to it; 0) is written as
    // its number, `#<decimal digits>`, never as that text, which is another name's; `#...` is not read.
    TokenName: {
        toText: (value) => tokenNameText(numberOf(value)),
        fromText: (text) => {
            const number = psio.nameToNumber(text);
            if (number === 0n) throw new Error(`"${text}" is not a token's name`);
            return { value: number };
        },
    },
    // The handle of a file in the content store: the content id's text, read strictly.
    // (Bytes that are no content id are written in hex, which does not read back.)
    ContentId: {
        toText: (value) => {
            const bytes = bytesOf(value);
            const text = cidText(bytes);
            return cidFromText(text) ? text : psio.toHex(bytes);
        },
        fromText: (text) => {
            const bytes = cidFromText(text);
            if (!bytes) throw new Error(`"${text}" is not a content id`);
            return { bytes };
        },
    },
    // The token ledger's numbers (rust/psibase/src/services/tokens.rs): an amount of a token (64 bits), a
    // sum of amounts (128 bits), a tag ("0" for none; 64 bits), and a transfer's number (64 bits; every one
    // is above 2^53).
    Amount: digits("an amount"),
    Volume: digits("a volume"),
    Tag: digits("a tag"),
    Seq: digits("a transfer's number"),
    // A hash of 32 bytes: its 64 hex digits, capitals when written, either case when read. The texts of
    // doc/consensus/vectors/checksum256-text.json, which the Rust and C++ tables are held to as well.
    Checksum256: {
        toText: (value) => psio.toHex(bytesOf(value)).toUpperCase(),
        fromText: (text) => {
            if (!HASH_DIGITS.test(text)) throw new Error(`"${text}" is not a hash's 64 hex digits`);
            return psio.fromHex(text);
        },
    },
    // An amount with its decimal places: its decimal number (see `decimalText` above).
    Decimal: {
        toText: decimalText,
        fromText: decimalOf,
        check: (value) => {
            const { places } = decimalParts(value);
            return places > BigInt(DECIMAL_PLACES_MOST) ? placesOutOfRange(places) : undefined;
        },
    },
};
const handlers = leafTypes;

/** How deps.ts tells a path the node does not have (`failure("refused", "the node refused the query (404)...")`). */
const NO_DOOR = failure("refused", "the node refused the query (404)");

const text = (json: string) => new TextEncoder().encode(json);
const refused = (why: string) => text(psio.requestError(why));
const notCompiled = (why: string) => refused(`the query does not meet the service's schema: ${why}`);

/** A text compiled for a service that takes pql: what to send, and how its answer is read. */
export type Compiled = {
    body: Uint8Array;
    /** The GraphQL answer (JSON) of the service's reply; undefined: it has other field definitions. Throws for a reply that cannot be read. */
    read(reply: Uint8Array, block?: number): Uint8Array | Promise<Uint8Array> | undefined;
};

export type PqlDeps = {
    /** `body` to the door of `contentType` on the app's host (door.ts), as the user: deps.ts. */
    post(app: string, contentType: string, body: Uint8Array, tellRefused: boolean, atLeast?: number): Promise<Stamped>;
    /**
     * The bytes of the service's `/pql-schema`; undefined: it has none (not found); "unasked": the node
     * would not say (it refuses this caller the path), which decides nothing.
     */
    schema(app: string): Promise<Uint8Array | undefined | "unasked">;
    /** The time, in milliseconds (for how soon a schema may be asked for again). Date.now where not given. */
    now?(): number;
};

/**
 * How long a service's schema is not asked for again after the `count`th fetch in a row that CHANGED
 * NOTHING of what is known (it could not be had, the node would not say, or it is the one held): 1 s,
 * 2 s, 4 s ... at most a minute. See `ask`.
 */
export const schemaHoldOff = (count: number) => Math.min(60_000, 1000 * 2 ** Math.min(Math.max(count, 1) - 1, 6));

export type Pql = ReturnType<typeof createPql>;

/**
 * Whose part of the account names the HOST's own questions use (the network's name, an app's verify services,
 * the key directory): not an account's name, so no app's part is this one.
 */
export const OWN_NAMES = "";

export const createPql = (deps: PqlDeps) => {
    // THE STORED SPELLINGS THIS HOST HAS READ ARE KEPT APART FOR EACH ASKER: one resolver (and its bounded
    // store, account-resolver.ts) for each app, used for that app's plugin's reads and subscriptions, for
    // what its plugin answers its pages (`displayAccounts`) and for its plugin's `account_names`; and one for
    // the host's own questions (`OWN_NAMES`). Never one for all: a plugin and a page have a clock, and an
    // answer that needs no request to Accounts comes sooner than one that does, so with one store an app
    // could tell which accounts ANOTHER app had named. An app asking about a number another app already
    // asked about has the node asked again.
    // (The resolver hands the numbers; the text sent to Accounts for them is written here, with the resolver's
    // own `namesQuery`.)
    const lookup = async (ids: bigint[], block?: number) => {
        const { body } = await deps.post("accounts", GRAPHQL, text(namesQuery(ids)), false, block);
        return JSON.parse(new TextDecoder().decode(body)).data?.accountNames;
    };
    let resolvers = new Map<string, ReturnType<typeof accountResolver>>();
    const namesOf = (asker: string) => {
        let resolver = resolvers.get(asker);
        if (!resolver) resolvers.set(asker, (resolver = accountResolver(lookup)));
        return resolver;
    };
    let display = viewDirectory(namesOf);

    /** What is known of each service: its schema, or null: it takes text. */
    const doors = new Map<string, psio.PqlSchema | null>();
    const asking = new Map<string, Promise<psio.PqlSchema | null | "unasked">>();
    /**
     * The schema (its hash) of each service that was seen, fresh from the service, not to have some text:
     * a service with a text door beside its pql one. While that schema is the one held, a text it does
     * not have goes to the text door without the schema being asked for again each time. (A schema that
     * replaces it is learnt as ever: by the service's "other field definitions" to a text that compiles.)
     */
    const lacking = new Map<string, number>();

    // A SCHEMA IS NEVER ASKED FOR TWICE WITH NOTHING CHANGED IN BETWEEN, EXCEPT AFTER A WAIT.
    //
    // What is known of a service is one of: nothing; it takes text (asked for once, never again); a
    // schema. A fetch that changes that is the only kind that may be followed by another at once.
    // A fetch that changes nothing (it THREW; the node would not say; the service publishes the
    // schema already held) is followed by a wait that doubles, 1 s to a minute (`schemaHoldOff`):
    // within it nothing is fetched and the answer is what is held ("unasked" where nothing is).
    //
    // Seen 2026-12-10, about 600 requests a second from one open tab for as long as it stayed open:
    // `vserver`'s "not found" for `/pql-schema` comes without `Access-Control-Allow-Origin`, so
    // from the supervisor's origin the fetch does not answer 404, it THROWS. The rejection was
    // passed on, nothing was remembered, and the resource plugin, whose subscription failed with
    // it, subscribed again at once: each time one more fetch. A thrown fetch now decides nothing
    // (the text goes to `/graphql`, which that service has), and is not repeated before the wait.
    const now = deps.now ?? (() => Date.now());
    const unchanged = new Map<string, { count: number; at: number }>();
    const held = (app: string): psio.PqlSchema | null | "unasked" => {
        const known = doors.get(app);
        return known === undefined ? "unasked" : known;
    };
    const ask = (app: string): Promise<psio.PqlSchema | null | "unasked"> => {
        const pending = asking.get(app);
        if (pending) return pending;
        const idle = unchanged.get(app);
        if (idle && now() - idle.at < schemaHoldOff(idle.count)) return Promise.resolve(held(app));
        const nothingNew = () => void unchanged.set(app, { count: (unchanged.get(app)?.count ?? 0) + 1, at: now() });
        const asked = (async () => {
            let bytes: Uint8Array | undefined | "unasked";
            try {
                bytes = await deps.schema(app);
            } catch {
                // It could not be asked (the network; an answer this origin may not read): not said.
                bytes = "unasked";
            }
            if (bytes === "unasked") {
                nothingNew();
                return held(app);
            }
            let schema: psio.PqlSchema | null = null;
            if (bytes)
                try {
                    schema = psio.loadSchema(bytes);
                } catch {
                    // A file of the service's site that is no schema: it takes text.
                }
            const before = doors.get(app);
            doors.set(app, schema);
            if (before !== undefined && (before === null) === (schema === null) && before?.hash === schema?.hash) nothingNew();
            else unchanged.delete(app);
            return schema;
        })().finally(() => asking.delete(app));
        asking.set(app, asked);
        return asked;
    };

    const compiled = (schema: psio.PqlSchema, query: string, asker: string): Compiled | { answered: Uint8Array } => {
        // A question about the schema is answered from it: nothing is sent.
        if (psio.isIntrospection(query)) return { answered: text(psio.introspect(schema, query, {})) };
        const made = psio.compileQuery(schema, query, { handlers });
        return {
            body: made.request,
            read: (reply, block) => {
                if (otherSchema(reply)) return undefined;
                // 64-bit integers as JSON numbers, as a text door writes them.
                // (Whose part of the names: the asker's, as it is when the answer is read.)
                return namesOf(asker)((nameOf) => text(psio.readAnswer(schema, made, reply, {
                    handlers: {
                        ...handlers,
                        AccountNumber: { ...handlers.AccountNumber, toText: (value) => nameOf(numberOf(value)) },
                    },
                    plain: true,
                })), block);
            },
        };
    };
    const why = (error: unknown) => {
        if (error instanceof psio.PqlCompileError) return error.toString();
        throw error;
    };
    const unread = (app: string, error: unknown) =>
        new Error(failure("refused", `${app}: the service's answer cannot be read: ${error instanceof Error ? error.message : String(error)}`));

    /** GraphQL text of `app`, answered as GraphQL: through `/pql` where the service has a schema. `asker`: whose part of the account names its answer is read with. */
    const graphql = async (app: string, body: Uint8Array, tellRefused: boolean, atLeast: number | undefined, asker: string): Promise<Stamped> => {
        const asText = () => deps.post(app, GRAPHQL, body, tellRefused, atLeast);
        let query: string;
        try {
            query = new TextDecoder("utf-8", { fatal: true }).decode(body);
        } catch {
            return asText();
        }
        let schema = doors.get(app);
        let fresh = false;
        if (schema === undefined) {
            const asked = await ask(app);
            if (asked === "unasked") return asText();
            schema = asked;
            fresh = true;
        }
        for (;;) {
            if (!schema) return asText();
            // The schema the service publishes now, once per query: when the text does not compile
            // against one held from before, or the service says it has other definitions.
            const again = async () => {
                const held: number = schema!.hash;
                const asked = await ask(app);
                fresh = true;
                schema = asked === "unasked" ? schema : asked;
                return asked !== "unasked" && asked?.hash !== held;
            };
            let made: ReturnType<typeof compiled>;
            try {
                made = compiled(schema, query, asker);
            } catch (error) {
                const reason = why(error);
                if (!fresh && lacking.get(app) !== schema.hash && (await again())) continue;
                if (schema) lacking.set(app, schema.hash);
                // Not in the schema the service publishes now: its text door may have it (see the top).
                try {
                    return await asText();
                } catch (unanswered) {
                    // No text door at all (a pql service on a node without the virtual `/graphql`):
                    // what the compiler said is the answer. Any other failure is told as it is.
                    if (!(unanswered instanceof Error) || !unanswered.message.startsWith(NO_DOOR)) throw unanswered;
                    return { body: notCompiled(reason), block: 0 };
                }
            }
            if ("answered" in made) return { body: made.answered, block: 0 };
            const reply = await deps.post(app, PQL, made.body, tellRefused, atLeast);
            let answer: Uint8Array | undefined;
            try {
                answer = await made.read(reply.body, reply.block);
            } catch (error) {
                // (The answer is read with a lookup of names. Where that lookup's request failed as a request, the
                // failure says nothing of the service's answer: it is handed on as it is.)
                if (failedAsRequest(error)) throw error;
                throw unread(app, error);
            }
            if (answer) return { ...reply, body: answer };
            if (!fresh && (await again())) continue;
            return { ...reply, body: refused(OTHER_DEFINITIONS) };
        }
    };

    return {
        /**
         * A query of any content type: GraphQL text is compiled where the service takes pql; all else is carried as it is.
         * `asker`: who is answered, for the account names in the answer (see the top of `createPql`). An app's plugin
         * reads its own service, so where none is said it is `app`; the host's own questions say `OWN_NAMES`.
         */
        post: (app: string, contentType: string, body: Uint8Array, tellRefused: boolean, atLeast?: number, asker: string = app): Promise<Stamped> =>
            contentType === GRAPHQL ? graphql(app, body, tellRefused, atLeast, asker) : deps.post(app, contentType, body, tellRefused, atLeast),
        /**
         * `query` (GraphQL text) for a subscription: compiled, for a service that takes pql; undefined: it
         * goes as text to `/graphql`: the service takes text, or the schema it publishes now does not have
         * this text and its text door may (see the top; a schema held from before is asked for again first).
         */
        async compile(app: string, query: string): Promise<Compiled | undefined> {
            let schema = doors.get(app);
            let fresh = schema === undefined;
            if (schema === undefined) {
                const asked = await ask(app);
                schema = asked === "unasked" ? null : asked;
            }
            for (;;) {
                if (!schema) return undefined;
                try {
                    const made = compiled(schema, query, app);
                    if ("answered" in made) throw new Error(failure("host", "a question about the schema is read, not subscribed to"));
                    return made;
                } catch (error) {
                    if (!(error instanceof psio.PqlCompileError)) throw error;
                    if (fresh || lacking.get(app) === schema.hash) return void lacking.set(app, schema.hash);
                    const asked = await ask(app);
                    fresh = true;
                    if (asked !== "unasked") schema = asked;
                }
            }
        },
        displayAccounts: (app: string, json: string, block?: number) => display(app, json, block),
        /**
         * The host call `account_names` of `asker`'s plugin: what each account is called, in the order asked, from
         * the asker's own part of the names (account-resolver.ts: `names`). `block`: the floor the read rides at.
         */
        accountNames: (asker: string, numbers: bigint[], block?: number): Promise<string[]> => namesOf(asker).names(numbers, block),
        /** The host call `account_of` of `asker`'s plugin: the number registered under exactly `spelling`, or undefined (account-resolver.ts: `numberOf`). */
        accountOf: (asker: string, spelling: string, block?: number): Promise<bigint | undefined> => namesOf(asker).numberOf(spelling, block),
        // Drop the connection's cache on a fork or chain reset, including in-flight lookups: every asker's part.
        resetNames: () => {
            resolvers = new Map();
            display = viewDirectory(namesOf);
        },
        /** The next query of `app` asks which door it has. */
        forget: (app: string) => void doors.delete(app),
    };
};
