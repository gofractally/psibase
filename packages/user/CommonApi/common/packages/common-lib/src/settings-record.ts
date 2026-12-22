// A PERSON'S SETTINGS OF AN APP, AS ONE TYPED PACKED RECORD: the page's side of
// rust/psibase_client_plugin/src/settings.rs, WHICH IS THE ONE STATEMENT OF THE RULES. What is here follows that
// file, refusal by refusal and in its order.
//
// An app declares what it keeps as a record, with psio's typed definitions (external/psio/js: `record(...)`; the
// same record its client plugin declares in Rust), and says which version of it this build knows:
// `settingsRecord(psio, Type, v)`. What that gives is the only way between the kept bytes and the record: `get`
// and `set`. WHERE the bytes are kept, and that they are sealed there, is not here: these are the plain bytes.
//
// NOTHING HERE PACKS OR UNPACKS A BYTE. psio's JavaScript does, as the record's own type: `validate`, `decode`
// and `encodeChecked`. What this file adds is the judgment around them: the size before anything is read, the
// version read alone, the word about what a later build wrote, and the one way from a record that was read to a
// record that is written.
//
// THIS FILE IMPORTS NOTHING, as ./settings.ts. psio is the caller's to hand in (`psio`: its `record` and its `u8`,
// which are all that is asked of it besides the record's type), so a page that keeps no record carries nothing of
// psio, and this library is not built from psio's sources.
//
// THE RULES FOR EVERY RECORD (settings.rs says why):
// - ITS FIRST MEMBER IS `v`, a `u8`: the version of what the members MEAN. Every member after it is optional. It is
//   a record that may grow, never a `fixed` one.
// - IT DECLARES PSIO'S CAP on itself (`maxDynamicData`). The cap is the ONE number for its size (`most`), written in
//   one place: the record's declaration. A cap is raised only together with a new `v`, and is never lowered.
// - IT GROWS AT ITS END, by members that are optional. So a build may be handed what a LATER build wrote: `get`
//   reads what this build knows and says that there is more (`later`). Such a record is shown and NOT WRITTEN BACK,
//   since what this build writes has lost the later build's members.
// - A NEW CASE OF A VARIANT NEEDS A NEW `v`: a build that does not know a case cannot skip it. With a new `v` the
//   older build answers that the record is another version's, which a page can word; with the same `v` the bytes are
//   no record to it (psio's refusal).
//
// WHAT IS HELD WHEN A RECORD IS DECLARED HERE, by psio's own schema of the type (`Type.schema`): it is a record that
// may grow, with a cap; its first member is `v`, a `u8`; every member after it is optional; and the version this
// build knows is a whole number from 1 to 255 (never 0, which is no version's). `settingsRecord` THROWS for a
// record that breaks one of these: the page that declares it does not load, which is what "does not build" is here.
// (Rust's description of a record has no member's name, so there the record's own word for its `v` is held to the
// first member each time one is read. Here the name is in psio's schema, and is held once.)
//
// WHAT THE RECORD'S TYPE DOES NOT HOLD HERE, AND DOES IN RUST: A NUMBER OF AN ENUM THAT NAMES NO CASE. On the wire
// an enum is its number, any number of its width, and that is deliberate (external/psio/docs/pssz-spec.md, 4.5):
// refusing a number that names no case is the typed layer's, and Rust's typed record does refuse it. psio's
// JavaScript has no way yet to declare an enum closed in a typed record (gofractally/psio issue 35), so a record
// that has an enum says so itself: `also`, the fourth thing `settingsRecord` is handed, which is asked about every
// record that is read and every one that is written, and whose answer is refused as psio's own refusal is. It goes
// when psio's JavaScript can declare an enum closed.

/** psio's Schema IR of a type, as far as the judgment reads it: a kind and what that kind holds. */
interface IrType {
    readonly value: { readonly type: string; readonly value: unknown };
}
interface IrMember {
    readonly name: string;
    readonly type: IrType;
}
interface IrRecord {
    readonly members: readonly IrMember[];
    readonly attributes: readonly { readonly name: string; readonly value: string | null }[];
}

/**
 * A TYPE OF PSIO'S, as far as this file uses one: what psio's typed definition of a record is (`record(...)` of
 * external/psio/js). `validate` never throws; `encodeChecked` is the validated write, which throws psio's error.
 */
export interface PsioType<T> {
    /** The name the type has in its own schema. */
    readonly name: string;
    /** The width of the record's header and of each offset: 1, 2 or 4 bytes, by the class of its cap. */
    readonly width: number;
    readonly schema: { readonly ir: { readonly types: readonly IrMember[] } };
    validate(bytes: Uint8Array): { readonly ok: true; readonly hasUnknown: boolean } | { readonly ok: false; readonly error: { readonly message: string } };
    decode(bytes: Uint8Array): T;
    encodeChecked(value: T): Uint8Array;
}

/**
 * WHAT IS ASKED OF PSIO besides the record's own type: its `u8` and its `record`, of which the reader of a `v`
 * alone is made (psio's `types` module is one: `import * as psio from ".../external/psio/js/src/types"`).
 */
export interface Psio<U8> {
    readonly u8: U8;
    record(name: string, fields: { v: U8 }, options: { maxDynamicData: number }): PsioType<{ v: number }>;
}

/**
 * Why bytes are no record of this build's, or a record has no bytes. A page words it for a person by the `kind`,
 * never by matching a text; there may be more reasons one day.
 * - `too-large`: `bytes` are more than the `most` of the record: too large to read.
 * - `version`: the record's `v` is `found`, and this build knows `known`: another build's record, which this one
 *   neither reads nor writes.
 * - `pssz`: psio's word (`why`): the bytes are not the record's packed form, or the record holds what its
 *   declaration does not allow.
 * - `later`: the record was read with a later build's members in it, and is not this build's to write. (Rust
 *   refuses that where the code is built. Here it is known only when it is tried.)
 */
export type SettingsRefused =
    | { readonly kind: "too-large"; readonly bytes: number; readonly most: number }
    | { readonly kind: "version"; readonly found: number; readonly known: number }
    | { readonly kind: "pssz"; readonly why: string }
    | { readonly kind: "later" };

/** What was asked for, or why not. */
export type SettingsOutcome<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly refused: SettingsRefused };

/**
 * A record out of the kept bytes: what this build knows of it, and whether a later build wrote more.
 * TO SHOW it: `shown`. TO CHANGE IT AND WRITE IT BACK: `known()`, which gives the record only when nothing of a
 * later build's is in the bytes. `set` does not take what `shown` lent of a later build's record. THAT IS NO
 * GUARANTEE: a COPY of what was lent is the caller's own record, `set` takes it, and what is written has lost the
 * later build's members.
 */
export interface SettingsGot<T> {
    /** What this build knows of the record, to show. */
    readonly shown: T;
    /** The bytes hold members this build does not know, of the record or of a record inside it. */
    readonly later: boolean;
    /** The record, to change and to write back with `set`: only where the bytes hold nothing but what this build knows. */
    known(): SettingsOutcome<T>;
}

/** An app's settings record: the two ways between its kept bytes and the record. */
export interface SettingsRecord<T> {
    /** The version of what the members mean that THIS BUILD knows. */
    readonly v: number;
    /** The most plain bytes a record takes: the cap it declares. More bytes are not read, and psio writes no more. */
    readonly most: number;
    /**
     * The record in `plain`. More than `most` bytes are refused BEFORE anything of them is read. Then the `v` alone
     * is read, by psio's reader of a record of which only `v` is known: bytes of another `v` are another build's
     * record, whatever its members hold. Bytes that break the record's frame are psio's to refuse, whatever stands
     * where the `v` would. Only bytes of this build's `v` are read as the record.
     */
    get(plain: Uint8Array): SettingsOutcome<SettingsGot<T>>;
    /**
     * The plain bytes of `record`: its one packed form, or nothing at all. THE RECORD IS THE CALLER'S OWN: one it
     * made, or one `known()` gave it. A record whose `v` is not this build's is refused; what psio refuses (a
     * record past its cap, one that holds what its declaration does not allow) is refused in psio's word.
     */
    set(record: T): SettingsOutcome<Uint8Array>;
}

/** A refusal as a few plain words that end a sentence about the settings ("these settings are ...", "they could not be saved: ..."), with its numbers in decimal. */
export const settingsRefusedWords = (refused: SettingsRefused): string => {
    switch (refused.kind) {
        case "too-large":
            return `too large (${refused.bytes} bytes; at most ${refused.most})`;
        case "version":
            return `written by ${refused.found > refused.known ? "a newer" : "another"} version (${refused.found}; this one knows ${refused.known})`;
        case "pssz":
            return `not valid (${refused.why})`;
        case "later":
            return "written by a later build (it holds more than this one knows)";
    }
};

const yes = <T>(value: T): SettingsOutcome<T> => ({ ok: true, value });
const no = <T>(refused: SettingsRefused): SettingsOutcome<T> => ({ ok: false, refused });

/** The largest cap of each class of psio's, by the width of a record's header and of each offset under it. */
const classCap = (width: number): number => (width === 1 ? 255 : width === 2 ? 65_535 : 4_294_967_295);

/**
 * WHAT HOLDS FOR EVERY RECORD, read from psio's schema of the type, or the declaration throws. The cap it declares
 * is what is returned.
 */
const sound = (type: PsioType<unknown>, v: number): number => {
    const unsound = (why: string): never => {
        throw new TypeError(`settings record ${type.name}: ${why}`);
    };
    if (!Number.isInteger(v) || v < 1 || v > 255) unsound("the version a build knows is a whole number from 1 to 255, never 0");
    const types = type.schema.ir.types;
    /** A type as it is, where the schema names it. */
    const plain = (named: IrType): IrType["value"] => {
        let at = named.value;
        for (let hops = 0; at.type === "Type" && hops <= types.length; hops++) {
            const name = (at.value as { type: string }).type;
            at = types.find((entry) => entry.name === name)?.type.value ?? unsound(`its schema names ${name} and has none`);
        }
        return at;
    };
    const own = types.find((entry) => entry.name === type.name)?.type.value;
    if (own?.type !== "Object") return unsound("a settings record is a record to psio that may grow");
    const { members, attributes } = own.value as IrRecord;
    if (attributes.some((attribute) => attribute.name === "definitionWillNotChange")) unsound("a settings record may grow: it is not fixed");
    const first = members[0] && plain(members[0].type);
    const leaf = first?.type === "Int" ? (first.value as { bits: number; isSigned: boolean }) : undefined;
    if (members[0]?.name !== "v" || leaf?.bits !== 8 || leaf.isSigned) unsound("the first member of a settings record is `v`, a u8");
    for (const member of members.slice(1)) if (plain(member.type).type !== "Option") unsound(`every member after \`v\` is optional: ${member.name} is not`);
    const cap = Number(attributes.find((attribute) => attribute.name === "maxDynamicData")?.value ?? NaN);
    if (!Number.isSafeInteger(cap) || cap < 1) unsound("a settings record declares its cap: maxDynamicData");
    return cap;
};

/** psio's own error: what its writer throws for a value that has no bytes. */
const psios = (error: unknown): error is Error => error instanceof Error && error.name === "PsszError";

/**
 * AN APP'S SETTINGS RECORD (see the top of this file): `Type` is psio's typed definition of the record, `v` the
 * version of it this build knows, and `psio` what psio's own `types` module gives (its `record` and `u8`).
 * Throws where the record is not a settings record.
 * `also`: WHAT THE TYPED RECORD HOLDS THAT ITS DECLARATION CANNOT SAY HERE (an enum's number that names no case:
 * the top of this file). It is handed a record of this build's `v` that psio took, and answers why it is no record
 * all the same, in the words psio's typed layer has for it, or nothing. What it answers is a `pssz` refusal, of the
 * bytes that were read and of the record that was to be written.
 */
export const settingsRecord = <T extends { readonly v: number }, U8>(psio: Psio<U8>, type: PsioType<T>, v: number, also?: (record: T) => string | undefined): SettingsRecord<T> => {
    const most = sound(type, v);
    // A settings record of which only its first member is known, under the largest cap of the record's own class:
    // how the `v` of bytes is read where the rest may be another build's. No member after `v` is read; psio's
    // reader does look at every slot after it as an offset, and refuses bytes whose slots are none.
    const head = psio.record("SettingsHead", { v: psio.u8 }, { maxDynamicData: classCap(type.width) });
    /** What `get` lent of a later build's record: not written back as it is. */
    const lent = new WeakSet<object>();
    return {
        v,
        most,
        get(plain) {
            if (plain.length > most) return no({ kind: "too-large", bytes: plain.length, most });
            const framed = head.validate(plain);
            if (!framed.ok) return no({ kind: "pssz", why: framed.error.message });
            const found = head.decode(plain).v;
            if (found !== v) return no({ kind: "version", found, known: v });
            const whole = type.validate(plain);
            if (!whole.ok) return no({ kind: "pssz", why: whole.error.message });
            const shown = type.decode(plain);
            const why = also?.(shown);
            if (why !== undefined) return no({ kind: "pssz", why });
            const later = whole.hasUnknown;
            if (later) lent.add(shown);
            return yes({ shown, later, known: () => (later ? no({ kind: "later" }) : yes(shown)) });
        },
        set(record) {
            if (lent.has(record)) return no({ kind: "later" });
            // (A `v` that is no number at all is psio's to refuse, below.)
            if (typeof record.v === "number" && record.v !== v) return no({ kind: "version", found: record.v, known: v });
            const why = also?.(record);
            if (why !== undefined) return no({ kind: "pssz", why });
            try {
                return yes(type.encodeChecked(record));
            } catch (error) {
                if (psios(error)) return no({ kind: "pssz", why: error.message });
                throw error;
            }
        },
    };
};
