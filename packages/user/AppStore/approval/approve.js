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
    const { publication: { release: row, listing }, hashes, schemas } = await plugin.call("installation_request", { id });
    if (!active) return;
    if (row.id !== id || (user && row.account !== user))
        throw new Error("Open this request with the account that started it.");
    el("app").textContent = "@" + row.app;
    el("account").textContent = "@" + row.account;
    el("folder").textContent = row.folder;
    el("expected").textContent = row.expected;
    if (listing) {
        el("question").textContent = "Publish and list this app?";
        el("scope").textContent = "This changes the public site and its client software, and creates or updates the App Store listing using this card and the files above.";
        el("card-title").textContent = listing.title;
        el("card-summary").textContent = listing.summary || "(No summary)";
        el("card-category").textContent = listing.category;
        el("listing").hidden = false;
        el("allow").textContent = "Publish and list";
    }

    if (hashes.length) {
        if (hashes.length > 2 || hashes.length !== schemas.length) throw new Error("Invalid module list.");
        el("question").textContent = "Install on-chain software?";
        el("scope").textContent = "This installs or replaces the service code and schema for @" + row.account +
            (hashes.length === 2 ? " and its query on @" + row.account + "+1. That account must belong to this app. It will be created if needed and will serve this site." : ".") +
            (listing ? " The App Store listing also changes." : "");
        const details = el("modules");
        for (let i = 0; i < hashes.length; i++) {
            for (const [label, hash] of [["Stored code", hashes[i]], ["Schema", schemas[i]]]) {
                const dt = document.createElement("dt"), dd = document.createElement("dd");
                dt.textContent = "@" + row.account + (i ? "+1" : "") + " · " + label + " SHA-256";
                dd.textContent = hash;
                details.append(dt, dd);
            }
        }
        details.hidden = false;
        el("warning").textContent = "Approve only code you trust. It can change this app’s data. This one-time decision applies to these exact files.";
        el("allow").textContent = "Install and publish";
    }

    async function decide(allow) {
        if (!active || el("allow").disabled) return;
        el("allow").disabled = el("deny").disabled = true;
        el("status").textContent = "Saving your decision…";
        await plugin.callAs(row.account, hashes.length ? "answer_install" : listing ? "answer_listing" : "answer_release", { id, allow });
        if (active) finish(allow ? "Approved once. Return to the requesting app to check publication." : "Declined.");
    }
    el("deny").onclick = () => decide(false).catch(failed);
    el("allow").onclick = () => decide(true).catch(failed);
    el("status").textContent = "";
    el("request").hidden = false;
}
plugin.onSession(() => finish("Account changed. Open the release request again."));
openRequest().catch(failed);
