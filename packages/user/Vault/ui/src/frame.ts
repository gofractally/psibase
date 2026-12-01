// The vault as Supervisor reaches it (gofractally/psibase#2334, sections 1
// and 3): a frame with no page of its own, which passes messages.
//
// - It takes messages from Supervisor's origin and nobody else: the origin
//   the browser puts on a message cannot be chosen by its sender, and the
//   frame also refuses to be anywhere but directly inside the window that
//   asks.
// - It takes Supervisor's word for which service is calling and for which
//   account. That is the one thing the vault trusts Supervisor for.
// - It holds no key itself. Each request goes to the vault's worker
//   (worker.ts), where the secret is used, and the worker's answer goes
//   back: a public key, a signature or derived bytes.

/** Supervisor's origin: this page's host with its first label replaced. */
const supervisor = `${location.protocol}//supervisor.${location.host.slice(location.host.indexOf(".") + 1)}`;

const core = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });

core.onmessage = (event: MessageEvent<{ id: string }>) =>
    window.parent.postMessage({ type: "vault-reply", ...event.data }, supervisor);

window.addEventListener("message", (event: MessageEvent) => {
    // Only Supervisor, and only as this frame's own parent.
    if (event.origin !== supervisor || event.source !== window.parent) return;
    const message = event.data;
    if (message?.type !== "vault-request" || typeof message.id !== "string") return;
    core.postMessage({
        id: message.id,
        service: message.service,
        account: message.account,
        request: message.request,
    });
});

// Not framed by Supervisor: nothing to do here.
if (window.parent !== window) window.parent.postMessage({ type: "vault-ready" }, supervisor);
