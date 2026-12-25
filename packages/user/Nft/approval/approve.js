// A request ID only selects a pending decision. Read all details from
// the NFT plugin, which rechecks the exact action when consuming it.
import { clientPlugin } from "/common/common-lib.js";

const plugin = clientPlugin();
const el = (id) => document.getElementById(id);
const args = new URLSearchParams(location.search);
const id = args.get("request");
const account = args.get("user");
const fail = (error) => {
    el("request").hidden = true;
    el("status").textContent = error.message || "Open this request again.";
};

async function decide(allow) {
    el("allow").disabled = el("deny").disabled = true;
    el("status").textContent = "Saving your decision…";
    await plugin.call("answer_request", { id, allow });
    el("request").hidden = true;
    el("status").textContent = allow ? "Allowed once." : "Declined.";
}
async function present() {
    if (!id || !/^[0-9a-f]{32}$/.test(id))
        throw new Error("No pending NFT request.");
    const row = await plugin.call("request", { id });
    if (row.id !== id || (account && row.account !== account))
        throw new Error("Open this request as the original account.");
    const nft = "NFT #" + row.nft;
    el("app").textContent = "@" + row.app + " asks @" + row.account;
    switch (row.operation) {
        case "accept":
            el("question").textContent = "Receive " + nft + "?";
            el("effect").textContent =
                "Accept this NFT into your account. Wallet handles any payment separately.";
            break;
        case "offer":
            el("question").textContent =
                "Offer " + nft + " to @" + row.to + "?";
            el("effect").textContent =
                "Once the recipient accepts the offer, they own the NFT.";
            break;
        case "withdraw":
            el("question").textContent = "Withdraw the offer of " + nft + "?";
            el("effect").textContent =
                "The recipient will no longer be able to accept this offer.";
            break;
        default:
            throw new Error("Unsupported NFT action.");
    }
    el("memo").hidden = !row.memo;
    el("memo").textContent = "App memo · " + row.memo;
    el("allow").onclick = () => decide(true).catch(fail);
    el("deny").onclick = () => decide(false).catch(fail);
    el("status").textContent = "";
    el("request").hidden = false;
}
plugin.onSession(() => {
    el("request").hidden = true;
});
present().catch(fail);
