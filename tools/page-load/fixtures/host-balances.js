// The script of host-balances.html (a page of an app's site may not carry an inline script).
import { clientPlugin } from "/common/common-lib.js";

const tokens = clientPlugin();
const list = document.getElementById("list");
const rows = new Map();
const draw = () => {
    list.replaceChildren(
        ...(rows.size
            ? [...rows.values()].map((b) => {
                  const li = document.createElement("li");
                  li.textContent = `Token #${b.token.id} ${b.token.label} ${b.amount}`;
                  return li;
              })
            : [Object.assign(document.createElement("li"), { textContent: "You have no tokens yet" })]),
    );
};
// Subscribe first, then read.
tokens.on("balance_changed", ({ balance }) => {
    rows.set(balance.token.id, balance);
    draw();
});
// More balances changed in one step than the plugin tells one by one (64): it says so once and
// names none. Nothing here can be applied: the page is read again.
tokens.on("many_balances_changed", () => read().catch(() => undefined));
tokens.onState((s) => {
    document.getElementById("state").textContent =
        s.status === "live" ? `live as ${s.user || "a guest"}` : `${s.status}${s.reason ? ": " + s.reason : ""}`;
});
const read = async () => {
    const page = await tokens.call("balances", { page: { first: 100, after: null, last: null, before: null } });
    rows.clear();
    for (const { node } of page.edges) rows.set(node.token.id, node);
    draw();
    window.__hostBalancesAt = performance.now();
};
tokens.onSession(() => read().catch(() => undefined));
read().catch((e) => (document.getElementById("state").textContent = `could not be read: ${e.message}`));
