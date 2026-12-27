// Test-side producer for the packed arguments and consumer for the packed
// answers. Keep independent of the production reader in service-wire.ts.
import { bytes, list, optional, record, u32, utf8 } from "../../../../../../external/psio/js/src/index";
import type { HostCall } from "./broker";

const request = record("Query", { content_type: utf8, body: bytes });
const read = record("read", { request });
const readAt = record("read_at", { request, at_least: u32 });
export const update = record("Update", { block: u32, answer: optional(bytes), events: list(bytes), time: optional(u32) });
const block = optional(record("Stamp", { number: u32, id: utf8 }));
const stamped = record("Stamped", { body: bytes, block });
const applied = record("Applied", { id: utf8, block, answers: optional(list(bytes)) });
const submit = record("Submit", {
    actions: list(record("TxAction", { service: utf8, method: utf8, data: bytes })),
    evidence: optional(list(record("Evidence", { verify_service: utf8, claim: bytes, proof: bytes }))),
    evidence_by: optional(list(utf8)),
    own: optional(list(u32)),
});

// Some tests spell input vectors as hex literals or byte lists.
function vector(value: unknown) {
    if (value instanceof Uint8Array) return value;
    if (typeof value === "string" && /^(?:[a-fA-F0-9]{2})*$/.test(value))
        return Uint8Array.from(value.match(/../g) ?? [], (b) => parseInt(b, 16));
    if (Array.isArray(value) && value.every((x) => Number.isInteger(x) && x >= 0 && x <= 255))
        return Uint8Array.from(value);
    throw Error("Invalid byte fixture");
}

export function frame(method: string, args: any): Pick<HostCall, "json" | "packed"> {
    if (method === "submit") {
        const actions = args.actions.map((a: any) => ({ ...a, data: vector(a.data) }));
        const evidence = args.evidence?.map((e: any) => ({ ...e, claim: vector(e.claim), proof: vector(e.proof) })) ?? null;
        return { json: "", packed: submit.encodeChecked({ actions, evidence, evidence_by: args.evidence_by ?? null, own: args.own ?? null }) };
    }
    if (method === "read" || method === "read_at" || method === "query" || method === "subscribe") {
        const request = { ...args.request, body: vector(args.request.body) };
        return { json: "", packed: method === "read_at" ? readAt.encodeChecked({ request, at_least: args.at_least }) : read.encodeChecked({ request }) };
    }
    return { json: JSON.stringify(args) };
}

/** A stub replacing answer() must consume the same outstanding method as the broker. */
export function unpackAnswer(host: unknown, id: number, method: string, body: Uint8Array | string) {
    const calls = (host as { serviceCalls: Map<number, string> }).serviceCalls;
    const asked = calls.get(id);
    if (method !== "next") calls.delete(id);
    if (!asked && typeof body === "string") return JSON.parse(body);
    if (typeof body === "string" || !asked) throw Error("Wrong broker reply channel");
    if (method === "error") return utf8.view(body);
    if (asked === "subscribe" && method === "next") return update.decode(body);
    if (asked === "query") return bytes.view(body);
    if (asked === "read" || asked === "read_at") return stamped.decode(body);
    if (asked !== "submit") throw Error("Unknown service reply");
    const { id: tx, block, answers } = applied.decode(body);
    return { id: tx, block, ...(answers === null ? {} : { answers }) };
}
