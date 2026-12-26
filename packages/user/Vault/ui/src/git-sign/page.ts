import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

import { epochs } from "../enter/epoch";
import { here } from "../place";
import { type GitReview, reviewPayload } from "./ssh";

const home =
    location.protocol +
    "//home." +
    location.host.slice(location.host.indexOf(".") + 1);
const $ = (id: string) => document.getElementById(id)!;
const approve = $("approve") as HTMLButtonElement;
let channel: MessagePort | undefined;
let worker: Worker | undefined;
let ended = false;
function finish(result: unknown = { ok: false, code: "declined" }) {
    if (ended) return;
    ended = true;
    approve.disabled = true;
    worker?.terminate();
    channel?.postMessage(result);
    channel?.close();
    if (window !== window.parent)
        window.parent.postMessage({ type: "vault-git-done" }, home);
}
function show(request: GitReview) {
    const { text, bytes } = reviewPayload(request);
    $("title").textContent = "Sign this Git " + request.kind + "?";
    $("status").textContent =
        "@" + request.app + " requests your Git signature.";
    $("user").textContent = "@" + request.account;
    $("context").textContent = "Repository · " + request.repository;
    $("key").textContent = request.expected;
    $("chain").textContent = request.chain;
    $("digest").textContent = bytesToHex(sha256(bytes));
    $("object").textContent = text;
    document.querySelector("main")!.hidden = false;
    approve.textContent = "Sign " + request.kind;
    // Ignore a click already in flight when the overlay opened.
    setTimeout(() => {
        if (!ended) approve.disabled = false;
    }, 1200);
    approve.onclick = (event) => {
        if (
            !event.isTrusted ||
            ended ||
            approve.disabled ||
            document.hidden ||
            worker
        )
            return;
        approve.disabled = true;
        worker = new Worker(new URL("./worker.ts", import.meta.url), {
            type: "module",
        });
        worker.onmessage = ({ data }) => finish(data);
        worker.onerror = () => finish({ ok: false, code: "git-unavailable" });
        worker.postMessage({ request, place: here(), epochs: epochs() });
    };
}
$("decline").onclick = () => finish();
window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") finish();
});
window.addEventListener("pagehide", () => finish());
window.addEventListener("message", (event) => {
    if (
        window === window.parent ||
        window.parent !== window.top ||
        event.source !== window.parent ||
        event.origin !== home ||
        ended
    )
        return;
    if (event.data?.type === "vault-git-cancel") return finish();
    if (channel || event.data?.type !== "vault-git-approve" || !event.ports[0])
        return;
    const { app, user } = event.data;
    channel = event.ports[0];
    channel.onmessage = ({ data }) => {
        channel!.onmessage = () => finish();
        if (
            ended ||
            !app ||
            !user ||
            data?.account !== user ||
            data?.app !== app
        )
            return finish();
        try {
            show(data);
        } catch {
            finish({ ok: false, code: "invalid-input" });
        }
    };
    channel.postMessage({ ready: true });
});
setTimeout(() => finish(), 120000);
