import { describe, expect, it } from "vitest";

import { LONG_VALUE, NO_SCHEMA, type PublishedSchema, bytesWords, cut, readArguments, readArgumentsJson } from "@shared/lib/action-arguments";
import * as psio from "../../../../../../external/psio/js/src/index";
import tokens from "./fixtures/tokens.schema.json";
import { TRANSFER } from "./fixtures/transfer";

// The schema the tokens service publishes, as its build writes it (tokens.schema.json), and one `transfer`
// packed against it: token 1, alice to bob, the largest amount, a memo and 18 bytes of data.
const published: PublishedSchema = { state: "published", text: JSON.stringify(tokens) };

describe("an action's arguments, read with the schema its service publishes", () => {
    // THE FAULT: somebody asked to accept a proposal saw "N packed bytes, could not be shown" and nothing of what it does.
    it("are shown by name with their values: accounts by name, numbers as text, a byte string as its length and first 16 bytes", () => {
        expect(readArguments(published, "transfer", TRANSFER)).toEqual({
            shown: true,
            arguments: [
                { name: "token_id", value: "1" },
                { name: "from", value: 'trustee: alice, beneficiary: alice, kind: 0, tag: 0' },
                { name: "to", value: 'trustee: bob, beneficiary: bob, kind: 0, tag: 0' },
                { name: "amount", value: "18446744073709551615" },
                { name: "memo", value: "rent for December" },
                { name: "data", value: "18 bytes: 00112233445566778899aabbccddeeff…" },
                { name: "flags", value: "0" },
                { name: "terms", value: "0" },
            ],
        });
    });
    it("are the same reading as one JSON object: every argument by name, no digit of a large number lost, a byte string as its length and first bytes", () => {
        const got = readArgumentsJson(published, "transfer", TRANSFER);
        expect(got.shown && JSON.parse(got.json)).toEqual({
            token_id: 1,
            // (A 64-bit number is its digits in a string, as the schema writes it: `tag`, and the amount.)
            from: { trustee: "alice", beneficiary: "alice", kind: 0, tag: "0" },
            to: { trustee: "bob", beneficiary: "bob", kind: 0, tag: "0" },
            // (An amount is a record of one member, `value`, on the wire: it is shown as that value, as the words are.)
            amount: "18446744073709551615",
            memo: "rent for December",
            data: "18 bytes: 00112233445566778899aabbccddeeff…",
            flags: 0,
            terms: 0,
        });
        // (The text itself holds the amount's digits: nothing was made a number on the way.)
        expect(got.shown && got.json).toContain('"amount":"18446744073709551615"');
        // (In the schema's order, as the arguments by name are.)
        expect(got.shown && Object.keys(JSON.parse(got.json))).toEqual((readArguments(published, "transfer", TRANSFER) as { arguments: { name: string }[] }).arguments.map((a) => a.name));
    });
    it("as JSON, a record of one member `value` is that value at any depth, and an action's own argument named `value` keeps its name", () => {
        // `set(value: Middle)`, `Middle { a: Inner, b: Inner, list: Inner[], only: Single }`, `Inner { value: u32 }`, `Single { n: u32 }`: packed here by psio from the JSON beside it.
        const member = (name: string, type: string) => `{"name":"${name}","type":{"value":{"Type":{"type":"${type}"}}},"attributes":[]}`;
        const record = (name: string, members: string[]) => `{"name":"${name}","type":{"value":{"Object":{"members":[${members.join(",")}],"attributes":[]}}},"attributes":[]}`;
        const TYPES = `{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[${record("Set", [member("value", "Middle")])},${record("Middle", [member("a", "Inner"), member("b", "Inner"), member("list", "Inners"), member("only", "Single")])},${record("Inner", [member("value", "U32")])},${record("Single", [member("n", "U32")])},{"name":"Inners","type":{"value":{"List":{"type":{"value":{"Type":{"type":"Inner"}}}}}},"attributes":[]},{"name":"U32","type":{"value":{"Int":{"bits":32,"isSigned":false}}},"attributes":[]}],"ir_version":1}`;
        const params = '{"value":{"Type":{"type":"Set"}}}';
        const type = psio.PsszSchema.fromJson(TYPES, "ijson").type(psio.PsszSchema.meta().type<psio.IrAnyType>("AnyType").jsonToValue(params, "ijson"));
        const packed = Array.from(type.jsonToPssz('{"value":{"a":{"value":7},"b":{"value":9},"list":[{"value":1},{"value":2}],"only":{"n":3}}}', "ijson"), (b) => b.toString(16).padStart(2, "0")).join("");
        const wrapped: PublishedSchema = { state: "published", text: `{"types":${TYPES},"actions":{"set":{"params":${params}}}}` };
        expect(readArguments(wrapped, "set", packed)).toEqual({ shown: true, arguments: [{ name: "value", value: "a: 7, b: 9, list: [1, 2], only: {n: 3}" }] });
        // (Only the name `value` is left out: a record of one member under another name keeps it.)
        const json = readArgumentsJson(wrapped, "set", packed);
        expect(json.shown && json.json).toBe('{"value":{"a":7,"b":9,"list":[1,2],"only":{"n":3}}}');
    });
    // THE FAULT (seen on a chain, 2026-12-22): a transaction's `publishAccount` was shown as bytes, "the service's schema has no action
    // "publishaccount"". A method travels as a number, whose text is lowercase; the schema spells the declared name.
    it("an action is found by its method's NUMBER: the lowercase text of a name the schema spells with capitals, and the `#` text of a name too long to spell", () => {
        const TYPES = '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"One","type":{"value":{"Object":{"members":[{"name":"n","type":{"value":{"Type":{"type":"U32"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"U32","type":{"value":{"Int":{"bits":32,"isSigned":false}}},"attributes":[]}],"ir_version":1}';
        const params = '{"value":{"Type":{"type":"One"}}}';
        const LONG = "anActionWhoseNameIsFarTooLongToBeSpelledInItsNumber";
        const schema: PublishedSchema = { state: "published", text: `{"types":${TYPES},"actions":{"publishAccount":{"params":${params}},"${LONG}":{"params":${params}},"not-a-name":{"params":${params}}}}` };
        const type = psio.PsszSchema.fromJson(TYPES, "ijson").type(psio.PsszSchema.meta().type<psio.IrAnyType>("AnyType").jsonToValue(params, "ijson"));
        const packed = Array.from(type.jsonToPssz('{"n":5}', "ijson"), (b) => b.toString(16).padStart(2, "0")).join("");
        const read = { shown: true, arguments: [{ name: "n", value: "5" }] };
        // (As the log and a staged transaction name it: the text of the number.)
        expect(psio.numberToMethod(psio.methodToNumber("publishAccount"))).toBe("publishaccount");
        expect(readArguments(schema, "publishaccount", packed)).toEqual(read);
        expect(readArguments(schema, "publishAccount", packed)).toEqual(read);
        expect(readArgumentsJson(schema, "publishaccount", packed)).toEqual({ shown: true, json: '{"n":5}' });
        const hashed = psio.numberToMethod(psio.methodToNumber(LONG));
        expect(hashed).toMatch(/^#[a-z2-7]{13}$/);
        expect(readArguments(schema, hashed, packed)).toEqual(read);
        // (Another name is another number.)
        expect(readArguments(schema, "publishaccounts", packed)).toEqual({ shown: false, why: 'The service\'s schema has no action "publishaccounts".' });
        // (A text that is no method's name makes no number: it is not the action whose name in the schema makes none either.)
        expect(psio.methodToNumber("no such!")).toBe(0n);
        expect(psio.methodToNumber("not-a-name")).toBe(0n);
        expect(readArguments(schema, "no such!", packed)).toEqual({ shown: false, why: 'The service\'s schema has no action "no such!".' });
    });
    it("as JSON too they are not shown, with the same reason, where they are not read", () => {
        expect(readArgumentsJson({ state: "none" }, "transfer", TRANSFER)).toEqual({ shown: false, why: NO_SCHEMA });
        expect(readArgumentsJson(published, "noSuchAction", TRANSFER)).toEqual({ shown: false, why: 'The service\'s schema has no action "noSuchAction".' });
        expect(readArgumentsJson(published, "transfer", "0a0b0c")).toEqual(readArguments(published, "transfer", "0a0b0c"));
        expect(readArgumentsJson(published, "transfer", "xyz")).toEqual({ shown: false, why: "The arguments are not bytes written as hex." });
    });
    it("are not shown, with the reason, where the service publishes no schema or the schema could not be asked for", () => {
        expect(readArguments({ state: "none" }, "transfer", TRANSFER)).toEqual({ shown: false, why: NO_SCHEMA });
        expect(readArguments({ state: "failed", why: "the node did not answer" }, "transfer", TRANSFER)).toEqual({ shown: false, why: "The service's schema could not be read: the node did not answer" });
        expect(readArguments({ state: "loading" }, "transfer", TRANSFER).shown).toBe(false);
    });
    it("are not shown, with the reason, where the schema has no such action, the bytes are not that action's, or the schema is no schema", () => {
        expect(readArguments(published, "noSuchAction", TRANSFER)).toEqual({ shown: false, why: 'The service\'s schema has no action "noSuchAction".' });
        // (A name every object has is not an action.)
        expect(readArguments(published, "constructor", TRANSFER)).toEqual({ shown: false, why: 'The service\'s schema has no action "constructor".' });
        const cutShort = readArguments(published, "transfer", TRANSFER.slice(0, 40));
        expect(cutShort.shown).toBe(false);
        expect(!cutShort.shown && cutShort.why).toMatch(/^The arguments do not read as the schema's "transfer": /);
        // Bytes of another action are not shown as this one's.
        expect(readArguments(published, "transfer", "0a0b0c").shown).toBe(false);
        expect(readArguments(published, "transfer", "xyz")).toEqual({ shown: false, why: "The arguments are not bytes written as hex." });
        const noSchema = readArguments({ state: "published", text: "<html>not found</html>" }, "transfer", TRANSFER);
        expect(!noSchema.shown && noSchema.why).toMatch(/^The service's schema could not be read: /);
    });
});

// A token's name and an icon's content id are shown as their texts, as the node and the supervisor write
// them (Supervisor/ui/src/host/pql.test.ts holds the same record, bytes and texts; so do the Rust and C++
// tests named there). NAMED is the schema Rust derives for `Named { issuer: AccountNumber, name:
// TokenName, icon: ContentId }`.
describe("the chain's leaf types among an action's arguments", () => {
    const NAMED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Named","type":{"value":{"Object":{"members":[{"name":"issuer","type":{"value":{"Type":{"type":"AccountNumber"}}},"attributes":[]},{"name":"name","type":{"value":{"Type":{"type":"TokenName"}}},"attributes":[]},{"name":"icon","type":{"value":{"Type":{"type":"ContentId"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"AccountNumber","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@2"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"AccountNumber"}}},"attributes":[]},{"name":"@2","type":{"value":{"Int":{"bits":64,"isSigned":false}}},"attributes":[]},{"name":"TokenName","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@2"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"TokenName"}}},"attributes":[]},{"name":"ContentId","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"bytes","type":{"value":{"Type":{"type":"@5"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"ContentId"}}},"attributes":[]},{"name":"@5","type":{"value":{"Custom":{"type":{"value":{"Array":{"type":{"value":{"Type":{"type":"@6"}}},"len":36}}},"id":"hex"}}},"attributes":[]},{"name":"@6","type":{"value":{"Int":{"bits":8,"isSigned":false}}},"attributes":[]}],"ir_version":1}';
    const HANDLE = "01551220000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const ICON = "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4";
    const named: PublishedSchema = { state: "published", text: `{"types":${NAMED},"actions":{"show":{"params":{"value":{"Type":{"type":"Named"}}}}}}` };
    it("a token's name is its text, and a content id is its text", () => {
        expect(readArguments(named, "show", `34000000004ca1ba48ab0ac83d2e133000${HANDLE}`)).toEqual({
            shown: true,
            arguments: [
                { name: "issuer", value: "mybank" },
                { name: "name", value: "usd-savings" },
                { name: "icon", value: ICON },
            ],
        });
    });
    // 1099522116011 decodes to "usd" and is not the code of "usd": it is shown as its number, never as that
    // name's text (the same number and text as Supervisor/ui/src/host/pql.test.ts and the Rust and C++ tests).
    it("a number that is no name's code is shown as #<its decimal digits>", () => {
        const read = readArguments(named, "show", `34000000004ca1ba48ab09a00000010000${HANDLE}`);
        expect(read.shown && read.arguments[1]).toEqual({ name: "name", value: "#1099522116011" });
        const none = readArguments(named, "show", `34000000004ca1ba48${"00".repeat(8)}${HANDLE}`);
        expect(none.shown && none.arguments[1]).toEqual({ name: "name", value: "#0" });
    });
    it("bytes that are no content id are shown in hex", () => {
        const other = `02${HANDLE.slice(2)}`;
        const read = readArguments(named, "show", `34000000004ca1ba48ab0ac83d2e133000${other}`);
        expect(read.shown && read.arguments[2]).toEqual({ name: "icon", value: other });
    });
});

// The token ledger's numbers are shown with every digit (the same record, bytes and texts as
// Supervisor/ui/src/host/pql.test.ts and the Rust and C++ tests named there). SUMS is the schema Rust
// derives for `Sums { amount: Amount, volume: Volume, tag: Tag }`.
describe("the token ledger's numbers among an action's arguments", () => {
    const SUMS =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Sums","type":{"value":{"Object":{"members":[{"name":"amount","type":{"value":{"Type":{"type":"Amount"}}},"attributes":[]},{"name":"volume","type":{"value":{"Type":{"type":"Volume"}}},"attributes":[]},{"name":"tag","type":{"value":{"Type":{"type":"Tag"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Amount","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Amount"}}},"attributes":[]},{"name":"Volume","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":128,"isSigned":false}}},"id":"Volume"}}},"attributes":[]},{"name":"Tag","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Tag"}}},"attributes":[]}],"ir_version":1}';
    const sums: PublishedSchema = { state: "published", text: `{"types":${SUMS},"actions":{"show":{"params":{"value":{"Type":{"type":"Sums"}}}}}}` };
    it("an amount, a volume and a tag are their decimal digits, none lost", () => {
        expect(readArguments(sums, "show", `20${"ff".repeat(8)}${"ff".repeat(16)}${"00".repeat(8)}`)).toEqual({
            shown: true,
            arguments: [
                { name: "amount", value: "18446744073709551615" },
                { name: "volume", value: "340282366920938463463374607431768211455" },
                { name: "tag", value: "0" },
            ],
        });
        // 2^53 + 1, the first number a float does not hold.
        expect(readArguments(sums, "show", "20393000000000000001000000000020000000000000000000" + "0700000000000000")).toEqual({
            shown: true,
            arguments: [
                { name: "amount", value: "12345" },
                { name: "volume", value: "9007199254740993" },
                { name: "tag", value: "7" },
            ],
        });
    });
});

// A transfer's number (`Seq`) is shown with every digit, also above 2^63. NUMBERED is the schema Rust derives
// for `Numbered { seq: Seq }` (rust/psibase/tests/service_schema.rs,
// `a_seq_is_its_digits_in_a_string_through_a_schema`, which holds this text and these bytes).
describe("a transfer's number among an action's arguments", () => {
    const NUMBERED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Numbered","type":{"value":{"Object":{"members":[{"name":"seq","type":{"value":{"Type":{"type":"Seq"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Seq","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Seq"}}},"attributes":[]}],"ir_version":1}';
    const numbered: PublishedSchema = { state: "published", text: `{"types":${NUMBERED},"actions":{"show":{"params":{"value":{"Type":{"type":"Numbered"}}}}}}` };
    it("a Seq above 2^63 is its decimal digits, none lost and no sign", () => {
        expect(readArguments(numbered, "show", "0807000000000000f0")).toEqual({
            shown: true,
            arguments: [{ name: "seq", value: "17293822569102704647" }],
        });
    });
});

// An amount with its decimal places (`Decimal`) is shown as its decimal number: the quantity with exactly
// its places after the point, and no point at none. PRICED is the schema Rust derives for `Priced {
// nothing, small, price, most }` (rust/psibase/tests/service_schema.rs,
// `a_decimal_is_its_decimal_number_through_a_schema`, which holds this text and these bytes; so does
// Supervisor/ui/src/host/pql.test.ts).
describe("an amount with its decimal places among an action's arguments", () => {
    const PRICED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Priced","type":{"value":{"Object":{"members":[{"name":"nothing","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"small","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"price","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"most","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Decimal","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"quantity","type":{"value":{"Type":{"type":"Quantity"}}},"attributes":[]},{"name":"precision","type":{"value":{"Type":{"type":"Precision"}}},"attributes":[]}],"attributes":[]}}},"id":"Decimal"}}},"attributes":[]},{"name":"Quantity","type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@3"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"@3","type":{"value":{"Int":{"bits":64,"isSigned":false}}},"attributes":[]},{"name":"Precision","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":8,"isSigned":false}}},"id":"Precision"}}},"attributes":[]}],"ir_version":1}';
    const priced: PublishedSchema = { state: "published", text: `{"types":${PRICED},"actions":{"show":{"params":{"value":{"Type":{"type":"Priced"}}}}}}` };
    // 0 at no places; 5 at 4 (zeros the quantity does not have); 125000 at 4 (a fraction that ends in
    // zeros); the largest quantity at the most places.
    it("a Decimal is its decimal number, with exactly its places", () => {
        expect(readArguments(priced, "show", "0404101c280202000800000000000000000202040805000000000000000202040848e801000000000002020808ffffffffffffffff")).toEqual({
            shown: true,
            arguments: [
                { name: "nothing", value: "0" },
                { name: "small", value: "0.0005" },
                { name: "price", value: "12.5000" },
                { name: "most", value: "184467440737.09551615" },
            ],
        });
    });
    // THE FAULT this keeps out: 15 at 9 places shown as "0.000000015" to the person asked to accept a
    // proposal, where every other reader of these bytes refuses them.
    it("more places than 8 are no decimal: the arguments are not shown, in the words of the type's own invariant", () => {
        const withPrice = (price: string) => `0404101c28020200080000000000000000020204080500000000000000${price}02020808ffffffffffffffff`;
        expect(readArguments(priced, "show", withPrice("020208080f00000000000000"))).toMatchObject({ shown: true, arguments: [{}, {}, { name: "price", value: "0.00000015" }, {}] });
        for (const [bytes, places] of [["020209080f00000000000000", 9], ["0202ff080f00000000000000", 255]] as const) {
            const read = readArguments(priced, "show", withPrice(bytes));
            expect(read.shown, bytes).toBe(false);
            expect(!read.shown && read.why, bytes).toBe(`The arguments do not read as the schema's "show": Value ${places} outside allowed Precision range: 0 to 8`);
        }
    });
});

describe("what is shown of a value", () => {
    it("a byte string is its length and at most its first 16 bytes; hex is for the eye only", () => {
        expect(bytesWords(new Uint8Array([]))).toBe("0 bytes");
        expect(bytesWords(new Uint8Array([7]))).toBe("1 byte: 07");
        expect(bytesWords(new Uint8Array(16).fill(0xab))).toBe(`16 bytes: ${"ab".repeat(16)}`);
        expect(bytesWords(new Uint8Array(17).fill(0xab))).toBe(`17 bytes: ${"ab".repeat(16)}…`);
    });
    it("a long value is cut, and says so; one that fits is whole", () => {
        expect(cut("a".repeat(LONG_VALUE))).toEqual({ text: "a".repeat(LONG_VALUE), cut: false });
        expect(cut("a".repeat(LONG_VALUE + 1))).toEqual({ text: `${"a".repeat(LONG_VALUE)}…`, cut: true });
    });
});
