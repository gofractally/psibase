// THE ACCOUNTS SERVICE'S OWN BYTES FOR AN ACCOUNT'S TRANSACTION SEQUENCE, FOR THE TESTS OF THIS PACKAGE.
//
// packages/system/Accounts/test/vectors/accounts-pql.json is written by the service's own test. It is READ FROM THE
// TREE when a test starts, and no byte or number of it is written in this package: its two cases of a transaction
// sequence, each FOUND BY ITS NAME there, word for word, and never by its place or by how many cases the file has.
// A case's `prepared` pair is the request for the case's one name and the whole answer of the running service.
//
// WHAT AN ANSWER SAYS is not written here either, and is not taken from the reader under test: it is read by psio's
// own reader of JSON, from the case's own text compiled here against the schema the service publishes
// (packages/system/Accounts/schema.bin). (The file's `rule` says the same number in words.)
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import * as psio from "../../../../../../external/psio/js/src/index";

type Prepared = { query: string; values: { name: string }; request: string; answer: string };
type Said = { getAccount: { txSequence: number } | null };

const ACCOUNTS = resolve(import.meta.dirname, "../../../../../system/Accounts");
const { cases } = JSON.parse(readFileSync(resolve(ACCOUNTS, "test/vectors/accounts-pql.json"), "utf8")) as { cases: { name: string; prepared: Prepared }[] };
const schema = psio.loadSchema(new Uint8Array(readFileSync(resolve(ACCOUNTS, "schema.bin"))));

const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** One case, by its name: the name it asks about, its request in hex, its answer's bytes (a copy each time), and what the answer says. */
const held = (name: string) => {
    const found = cases.find((c) => c.name === name);
    if (!found) throw new Error(`accounts-pql.json has no case named "${name}"`);
    const { prepared } = found;
    const says = psio.loadPrepared<object, Said>(psio.prepareArtifact(schema, prepared.query)).read(bytesOf(prepared.answer)).data;
    return { name: prepared.values.name, request: prepared.request, answer: () => bytesOf(prepared.answer), says };
};

const account = held("the transaction sequence of an account");
const nobody = held("the transaction sequence of a name that is no account's");
const last = account.says?.getAccount?.txSequence;
if (typeof last !== "number" || last <= 0) throw new Error("accounts-pql.json: the answer for an account says no sequence above zero");
if (!nobody.says || nobody.says.getAccount !== null) throw new Error("accounts-pql.json: the answer for a name that is no account's does not say that there is no account");

/**
 * The two held cases. `account`: an account of the test chain, and `last`, the sequence its answer says (above
 * zero). `nobody`: a name that is no account's, whose answer says that there is no account.
 */
export const heldSequence = {
    account: { name: account.name, request: account.request, answer: account.answer, last },
    nobody: { name: nobody.name, request: nobody.request, answer: nobody.answer },
};
