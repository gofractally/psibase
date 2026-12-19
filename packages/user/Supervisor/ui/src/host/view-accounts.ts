// Some first-party plugins format a number again *after* reading a PQL
// answer. Only these account-valued members in their view APIs are names.
// In particular, never interpret a title, label, group name, memo, error,
// arbitrary GraphQL alias or another app's records as account numbers.
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { accountResolver } from "../../../../../shared-ui/lib/account-resolver";

const fields = new Map([
    ["tokens", new Set([
        "user", "issuer", "creditor", "debitor", "custodian", "trustee", "beneficiary", "asker", "sender",
        "from_holder", "from_owner", "to_holder", "to_owner", "by", "app", "asked_of", "account", "keeper", "party",
    ])],
    ["exchange", new Set(["user", "issuer"])],
    ["favor", new Set(["account", "peer", "from", "to", "payee"])],
    ["contacts", new Set(["account", "app"])],
    ["profiles", new Set(["account", "app"])],
    ["chat", new Set(["account", "user", "admin", "peer", "from", "to", "last_from"])],
    ["invite", new Set(["account"])],
    ["ipfs", new Set(["account"])],
]);

type Resolver = ReturnType<typeof accountResolver>;

function viewAccounts(app: string, json: string, resolverOf: (app: string) => Resolver, block?: number) {
    const names = fields.get(app);
    if (!names || !json.includes('"#')) return json;
    // (The names this app's askings brought, and no other app's: pql.ts, `namesOf`.)
    const resolve = resolverOf(app);
    // Consume whole JSON string tokens, including escapes, so a string
    // containing e.g. '"issuer":"#..."' stays text. Preserve bytes outside
    // the selected values, including u64s above Number.MAX_SAFE_INTEGER.
    const token = /"((?:[^"\\]|\\.)*)"(?:\s*:\s*"(#[i-p][a-z2-7]{10}[aiqy]a(?:\+[1-9][0-9]{0,2})?)")?/g;
    return resolve((nameOf) => json.replace(token, (whole, field, value) => {
        if (!value || !names.has(field)) return whole;
        const id = accountNumberFromString(value);
        if (id === 0n) return whole;
        return whole.slice(0, -value.length - 1) + nameOf(id) + '"';
    }), block);
}

// A plugin may emit an event immediately after a reply. Deliver them in
// order without making other apps wait for the directory. The common path
// (no lookup required and no queue) is synchronous.
export function viewDirectory(resolverOf: (app: string) => Resolver) {
    const pending = new Map<string, { tail: Promise<string>; count: number }>();
    return (app: string, json: string, block?: number): string | Promise<string> => {
        const queue = pending.get(app);
        if (queue && queue.count >= 128) return Promise.reject(new Error("too many messages waiting for account names"));
        const read = () => viewAccounts(app, json, resolverOf, block);
        const answer = queue ? queue.tail.then(read, read) : read();
        if (typeof answer === "string") return answer;
        const active = queue ?? { tail: answer, count: 0 };
        active.count++;
        active.tail = answer.finally(() => {
            if (--active.count === 0) pending.delete(app);
        });
        pending.set(app, active);
        return active.tail;
    };
}
