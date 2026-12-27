// Wire definitions correspond to psibase_client_plugin::host::api::args,
// Stamped, Applied and psibase_broker::Submit. The broker authenticates
// the origin, service list and pending reply ID separately.
import { bytes, list, optional, record, u32, utf8 } from "../../../../../../external/psio/js/src/index";

const request = record("Query", { content_type: utf8, body: bytes });
const query = record("query", { request });
const at = record("read_at", { request, at_least: u32 });
const block = optional(record("Stamp", { number: u32, id: utf8 }));
const stamped = record("Stamped", { body: bytes, block });
const update = record("Update", { block: u32, answer: optional(bytes), events: list(bytes), time: optional(u32) });
const applied = record("Applied", { id: utf8, block, answers: optional(list(bytes)) });
const submit = record("Submit", {
    actions: list(record("TxAction", { service: utf8, method: utf8, data: bytes })),
    evidence: optional(list(record("Evidence", { verify_service: utf8, claim: bytes, proof: bytes }))),
    evidence_by: optional(list(utf8)),
    own: optional(list(u32)),
});

export const isServiceMethod = (method: string) => ["query", "read", "read_at", "subscribe", "submit"].includes(method);
export function serviceArgs(method: string, body?: Uint8Array) {
    if (!body) throw Error("Invalid packed service arguments");
    if (method === "submit") {
        const p = submit.view(body);
        const evidence = p.get("evidence"),
            signers = p.get("evidence_by"),
            own = p.get("own");
        return {
            actions: Array.from(p.get("actions"), (a) => ({ service: a.get("service"), method: a.get("method"), data: a.get("data") })),
            evidence:
                evidence &&
                Array.from(evidence, (e) => ({ verify_service: e.get("verify_service"), claim: e.get("claim"), proof: e.get("proof") })),
            evidence_by: signers && Array.from(signers),
            own: own && Array.from(own),
        };
    }
    if (method !== "subscribe" && method !== "read_at" && method !== "query" && method !== "read") throw Error("Unknown packed service request");
    const floor = method === "read_at" ? at.view(body) : undefined;
    const q = (floor ?? query.view(body)).get("request");
    return { request: { content_type: q.get("content_type"), body: q.get("body") }, at_least: floor?.get("at_least") ?? 0 };
}
export function serviceResult(method: string, value: unknown): Uint8Array {
    switch (method) {
        case "query":
            return bytes.encodeChecked(value as Uint8Array);
        case "subscribe":
            return update.encodeChecked(value as Parameters<typeof update.encodeChecked>[0]);
        case "submit":
            return applied.encodeChecked(value as Parameters<typeof applied.encodeChecked>[0]);
        case "read":
        case "read_at":
            return stamped.encodeChecked(value as Parameters<typeof stamped.encodeChecked>[0]);
        default:
            throw Error("Unknown packed service reply");
    }
}
