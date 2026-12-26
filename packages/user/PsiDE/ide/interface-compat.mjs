// Compare only the part of the provider used by the consumer. Requests flow
// from consumer to provider. Results and events flow in the reverse direction.
import { PsszSchema } from "./sdk/pql/pssz.js";
import { psszEvolvesFrom, psszEquivalent } from "./sdk/pql/pssz-evolve.js";

const decoder = new TextDecoder("utf8", { fatal: true });
export const encode = (value) => new TextEncoder().encode(value);
export const json = (bytes) => JSON.parse(decoder.decode(bytes));
export const pack = (value) => encode(JSON.stringify(value, null, 2) + "\n");
export const sha256 = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
    (v) => v.toString(16).padStart(2, "0"),
  ).join("");
export function accountName(account) {
  if (
    typeof account !== "string" ||
    !/^[a-z][a-z0-9-]{0,23}(?:\+[1-9]\d{0,2})?$/.test(account) ||
    /--|-($|\+)/.test(account) ||
    Number(account.split("+")[1] || 0) > 255
  )
    throw Error("Invalid service account");
  return account;
}

function parseContract(schema) {
  const ir = PsszSchema.fromJson(JSON.stringify(schema.types));
  const any = PsszSchema.meta().type("AnyType");
  return (node) => ir.type(any.jsonToValue(JSON.stringify(node)));
}

export function compareContracts(pinned, target, uses = {}) {
  const account = accountName(pinned.service);
  const issues = [];
  const issue = (path, reason, code = "incompatible") =>
    issues.push({ path, reason, code });
  const result = () => ({ account, ok: !issues.length, issues });
  if (target?.service !== account) {
    issue(account, "No matching installed schema", "unavailable");
    return result();
  }
  try {
    const before = parseContract(pinned),
      after = parseContract(target);
    function compare(path, a, b, direction) {
      if (a == null && b == null) return;
      if (a == null || b == null) return issue(path, "Type added or removed");
      const local = before(a),
        remote = after(b);
      const check =
        direction === "request"
          ? psszEvolvesFrom(local, remote)
          : direction === "response"
            ? psszEvolvesFrom(remote, local)
            : psszEquivalent(local, remote);
      if (!check.ok)
        issue(
          path + (check.path === "(root)" ? "" : check.path),
          check.reason,
          check.code,
        );
    }
    for (const method of uses.methods ?? Object.keys(pinned.actions)) {
      if (
        !Object.hasOwn(pinned.actions, method) ||
        !Object.hasOwn(target.actions, method)
      ) {
        issue(method, "Required action is missing", "function-removed");
        continue;
      }
      const a = pinned.actions[method],
        b = target.actions[method];
      compare(method + "(args)", a.params, b.params, "request");
      compare(method + "(result)", a.result, b.result, "response");
    }
    for (const event of uses.events ?? []) {
      const [kind, name] = event.split(".");
      const a = pinned[kind]?.[name],
        b = target[kind]?.[name];
      if (
        !["history", "merkle"].includes(kind) ||
        !a?.type ||
        !b?.type ||
        a.access !== b.access
      )
        issue(event, "Event removed or access changed");
      else compare(event, a.type, b.type, "response");
    }
    for (const table of uses.tables ?? []) {
      const [db, id] = table.split(".");
      const lookup = (s) =>
        s.database?.[db]?.find((t) => String(t.table) === id);
      const a = lookup(pinned),
        b = lookup(target);
      if (!a || !b) {
        issue(table, "Table is missing");
        continue;
      }
      compare(table, a.type, b.type, "response");
      if (a.indexes.length !== b.indexes.length)
        issue(table, "Table indexes changed");
      for (const [n, cols] of a.indexes.entries()) {
        const other = b.indexes[n];
        if (!other || other.length !== cols.length) {
          issue(table, "Key columns changed");
          continue;
        }
        for (const [i, key] of cols.entries()) {
          const k = other[i];
          if (
            key.transform !== k.transform ||
            JSON.stringify(key.path) !== JSON.stringify(k.path)
          )
            issue(table, "Key path or transform changed");
          compare(
            table + ".index[" + n + "][" + i + "]",
            key.type,
            k.type,
            "exact",
          );
        }
      }
    }
  } catch (error) {
    issue(
      account,
      "Cannot establish PSIO compatibility. " + error.message,
      "malformed-schema",
    );
  }
  return result();
}
