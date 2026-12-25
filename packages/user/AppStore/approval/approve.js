// The URL can select a request. Only the store plugin can identify its
// caller, account, path and content. It checks those again on the retry.
import { clientPlugin } from "/common/common-lib.js";

const plugin = clientPlugin();
const el = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const id = params.get("request");
const user = params.get("user");
let active = true;

function finish(message) {
    active = false;
    el("request").hidden = true;
    el("status").textContent = message;
}
function failed(error) {
    if (active) finish(error.message || "Open the release request again.");
}

async function openRequest() {
    if (!id || !/^[0-9a-f]{32}$/.test(id)) throw new Error("No pending release request.");
    const row = await plugin.call("release_request", { id });
    if (!active) return;
    if (row.id !== id || (user && row.account !== user))
        throw new Error("Open this request with the account that started it.");
    el("app").textContent = "@" + row.app;
    el("account").textContent = "@" + row.account;
    el("folder").textContent = row.folder;
    el("expected").textContent = row.expected;

    async function decide(allow) {
        if (!active || el("allow").disabled) return;
        el("allow").disabled = el("deny").disabled = true;
        el("status").textContent = "Saving your decision…";
        await plugin.callAs(row.account, "answer_release", { id, allow });
        if (active) finish(allow ? "Approved once. Return to the requesting app to check publication." : "Declined.");
    }
    el("deny").onclick = () => decide(false).catch(failed);
    el("allow").onclick = () => decide(true).catch(failed);
    el("status").textContent = "";
    el("request").hidden = false;
}
plugin.onSession(() => finish("Account changed. Open the release request again."));
openRequest().catch(failed);
