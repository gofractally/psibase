// THE DOCK'S CHECK OF AN APP'S MESSAGE ENVELOPE, against the schema the app publishes.
//
// Every blob an app's page passes through `dock.peer`, and every blob that arrives for one, is a MessageEnvelope
// (rust/psibase_client_plugin/src/message.rs: `{ app, type, version, sealed, body, id? }`, pssz). Each app
// publishes its message schema with its site at `/message-schema` (`{ app, version, messages: [{ name, sealed,
// inside, schema }], calls: [{ name, request, reply }] }`, pssz). The dock reads THE HEADER of the envelope and
// checks, the same on the way out and on the way in:
//   - `app` is the app the dock itself says the blob is of (the frame it came from; the label the node passed):
//     the dock is the witness, and a blob that names another app is refused;
//   - `type` is a message of that app's schema that an envelope may name;
//   - the envelope says `sealed` exactly where the schema declares the type sealed;
//   - an `id` (one half of a call) only on a type that is some call's request or reply.
//
// THE DOCK NEVER READS A BODY, sealed or clear: `body` stays the bytes it was. Nor a type's own schema.
//
// THE SCHEMA is fetched once per app per dock session, and again (no more than once in `REFETCH_MS`) when an
// envelope names a higher version than the one held, or when the app had none.
//
// STRICT OR WARN IS ONE CONSTANT AND ONE CODE PATH (`PEER_SCHEMA_STRICT`, read in `check` below and nowhere else).
// THE OWNER HAS NOT RULED WHICH: strict is the default here.
//
// Nothing here touches the document or the network: the fetch and the codec are handed in.

/**
 * true: what fails the check is REFUSED (the sender's page gets a typed error; an arriving blob is dropped).
 * false: it is passed on as it was and a warning is logged.
 * AWAITS THE OWNER'S RULING (strict vs warn). Read in ONE place: `check`, below.
 */
export const PEER_SCHEMA_STRICT = true;

/** No sooner than this is an app's schema fetched again. */
export const REFETCH_MS = 60_000;

export type SchemaCode =
    /** Not an envelope; or one that names another app than the dock says it is of; or a call's id on a type that is no call's. */
    | "bad-envelope"
    /** The app's schema has no such message type (at that version), or the type is sealed and sent clear, or clear and says sealed. */
    | "unknown-type"
    /** The app publishes no message schema. */
    | "no-schema";

/** An envelope less its body. */
export type Header = { app: string; type: string; version: number; sealed: boolean; id?: bigint };
/** A published schema, as much as the dock reads: never a type's own schema. */
export type Published = { app: string; version: number; messages: { name: string; sealed: boolean; inside: string }[]; calls: { name: string; request: string; reply: string }[] };

/** The packed records (./peer-schema-codec.ts). Each gives null for bytes that are not one. */
export interface SchemaCodec {
    header(data: Uint8Array): Header | null;
    published(data: Uint8Array): Published | null;
}

/** Which half of which call an envelope is. */
export type Half = { half: "request" | "reply"; call: string; id: bigint; reply: string };
export type Verdict = { ok: true; header?: Header; call?: Half } | { ok: false; code: SchemaCode; message: string };

export interface SchemaCheck {
    /** Whether `data`, which the dock says is of `app`, may pass. */
    check(app: string, data: Uint8Array): Promise<Verdict>;
    /** Every schema held is dropped (the account changed). */
    reset(): void;
}

export const schemaCheck = (deps: {
    /** The bytes of `app`'s `/message-schema`; null: it has none. Rejects when the node could not be asked. */
    fetch(app: string): Promise<Uint8Array | null>;
    codec(): Promise<SchemaCodec>;
    now(): number;
    warn(text: string): void;
    /** For a test of the other setting only. */
    strict?: boolean;
}): SchemaCheck => {
    const held = new Map<string, { of: Promise<Published | null>; at: number }>();
    const load = (app: string) => {
        const of = Promise.all([deps.fetch(app), deps.codec()]).then(([bytes, codec]) => {
            const published = bytes ? codec.published(bytes) : null;
            // (A document that says it is another app's is not this app's schema.)
            return published && published.app === app && published.version > 0 ? published : null;
        });
        held.set(app, { of, at: deps.now() });
        // (The node could not be asked: not kept, so that the next blob asks again.)
        of.catch(() => held.get(app)?.of === of && held.delete(app));
        return of;
    };
    /** The app's schema: the one held, or fetched again when `version` is more than it has and enough time went by. */
    const schemaOf = async (app: string, version: number): Promise<Published | null> => {
        const had = held.get(app);
        if (!had) return load(app);
        const now = await had.of;
        if ((now === null || now.version < version) && deps.now() - had.at >= REFETCH_MS && held.get(app) === had) return load(app);
        return held.get(app)?.of ?? now;
    };
    const no = (code: SchemaCode, message: string): Verdict => ({ ok: false, code, message });
    const judge = async (app: string, data: Uint8Array): Promise<Verdict> => {
        const header = (await deps.codec()).header(data);
        if (!header || !header.app || !header.type || header.version === 0) return no("bad-envelope", "not a message envelope");
        if (header.app !== app) return no("bad-envelope", `an envelope of "${header.app.slice(0, 32)}" from a page of ${app}`);
        let schema: Published | null;
        try {
            schema = await schemaOf(app, header.version);
        } catch {
            return no("no-schema", `the message schema of ${app} could not be read`);
        }
        if (!schema) return no("no-schema", `${app} publishes no message schema`);
        const name = header.type.slice(0, 32);
        if (header.version > schema.version) return no("unknown-type", `${app} publishes version ${schema.version} of its message schema, not ${header.version}`);
        const of = schema.messages.find((m) => m.inside === "" && m.name === header.type);
        if (!of) return no("unknown-type", `"${name}" is not a message type of ${app}`);
        if (of.sealed && !header.sealed) return no("unknown-type", `"${name}" is a sealed type of ${app} and was sent clear`);
        if (!of.sealed && header.sealed) return no("unknown-type", `"${name}" is a clear type of ${app} and claims to be sealed`);
        if (header.id === undefined) return { ok: true, header };
        const asked = schema.calls.find((c) => c.request === header.type);
        const answered = schema.calls.find((c) => c.reply === header.type);
        if (asked) return { ok: true, header, call: { half: "request", call: asked.name, id: header.id, reply: asked.reply } };
        if (answered) return { ok: true, header, call: { half: "reply", call: answered.name, id: header.id, reply: answered.reply } };
        return no("bad-envelope", `"${name}" is no call's request or reply and carries a call's id`);
    };
    return {
        reset: () => held.clear(),
        // THE ONE CODE PATH OF STRICT OR WARN.
        async check(app, data) {
            const verdict = await judge(app, data);
            if (verdict.ok || (deps.strict ?? PEER_SCHEMA_STRICT)) return verdict;
            deps.warn(`dock.peer (${app}): ${verdict.code}: ${verdict.message} - passed on (PEER_SCHEMA_STRICT is false)`);
            return { ok: true };
        },
    };
};
