// THE BRANDING SERVICE'S OWN BYTES FOR THE NETWORK'S NAME, FOR THE TESTS OF THIS PACKAGE.
//
// packages/user/Branding/service/tests/vectors/branding-pql.json is written by the service's own test. It is READ
// FROM THE TREE when a test starts, and no byte of it is written in this package: the case whose text is the one
// this package prepares (../queries/branding/network-name.graphql), posted as GraphQL text, FOUND BY THAT TEXT and
// never by its place in the file. Its request is what the text compiles to against the schema the service publishes;
// its two answers are the service's whole answers on a chain where no name was ever set (`unset`) and after one was
// (`set`), each with the name the file states beside it.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

/** One answer of the file's case: the GraphQL answer, and the whole answer of the pql door in hex lines. */
type Side = { json: { data: { networkName: string } }; answer: string[] };
type Case = { query: string; as: string; request: string[]; unset: Side; set: Side; gated: { guest: number; nobody: number } };

/** The text this package prepares, and how the file's case posts it. */
const TEXT = "query { networkName }";
const { cases } = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../Branding/service/tests/vectors/branding-pql.json"), "utf8")) as { cases: Case[] };
const found = cases.find((c) => c.query === TEXT && c.as === "application/graphql");
if (!found) throw new Error(`branding-pql.json has no case of the text "${TEXT}" posted as application/graphql`);

export const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (lines: string[]) => Uint8Array.from(lines.join("").match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** One side as a test takes it: the name the file states, and the bytes of the service's answer (a copy each time). */
const side = ({ json, answer }: Side) => ({ name: json.data.networkName, json, answer: () => bytesOf(answer) });

/**
 * The held case: the request in hex, the two answers, and `gated`: the status the file states the node answers with
 * where it makes visitors sign in, to a guest's token and to no token at all.
 */
export const heldName = { request: found.request.join(""), unset: side(found.unset), set: side(found.set), gated: found.gated };
