// Home supplies the trusted surface. Only Vault sees the grant and input.
// Supervisor's hidden host must be the one Home made for this session.
import { HOST_FRAME_ID } from "./carry";
import "./http-credential.css";

export function listenForCredentials(
    supervisor: string,
    vault: string,
    current: (app: string, user: string) => boolean,
) {
    let open = false;
    window.addEventListener("message", (event) => {
        const host = document.getElementById(
            HOST_FRAME_ID,
        ) as HTMLIFrameElement | null;
        const git = event.data?.type === "psibase-git-review";
        if (
            !host?.contentWindow ||
            event.source !== host.contentWindow ||
            event.origin !== supervisor ||
            (!git && event.data?.type !== "psibase-http-setup")
        )
            return;
        const { ticket, app, user } = event.data;
        // Forward a private port once, to Vault only. Home decides whether
        // this is still the foreground page and personal account. It neither
        // reads the Git object nor receives the signature.
        const port = git ? event.ports[0] : undefined;
        if (
            git
                ? !port
                : typeof ticket !== "string" || !/^[a-f0-9]{32}$/.test(ticket)
        )
            return;
        if (open || !current(app, user)) {
            port?.postMessage({ ok: false, code: "unavailable" });
            port?.close();
            return;
        }
        open = true;
        const dialog = document.createElement("dialog");
        dialog.className = "http-credential";
        dialog.setAttribute(
            "aria-label",
            git ? "Review Git signature in Vault" : "Connect in Vault",
        );
        const frame = document.createElement("iframe");
        frame.title = git ? "Vault Git signature" : "Vault connection";
        frame.referrerPolicy = "origin";
        frame.src =
            vault +
            (git ? "/git-sign.html" : "/http-credential.html#" + ticket);
        if (port)
            frame.addEventListener(
                "load",
                () => {
                    if (
                        !current(app, user) ||
                        !host.isConnected ||
                        !frame.contentWindow
                    ) {
                        port.postMessage({ ok: false, code: "unavailable" });
                        port.close();
                        return close();
                    }
                    frame.contentWindow.postMessage(
                        { type: "vault-git-approve", app, user },
                        vault,
                        [port],
                    );
                },
                { once: true },
            );
        const close = () => {
            window.removeEventListener("message", heard);
            window.clearTimeout(timeout);
            window.clearInterval(watch);
            dialog.close();
            dialog.remove();
            open = false;
        };
        const heard = (reply: MessageEvent) => {
            if (
                reply.source === frame.contentWindow &&
                reply.origin === vault &&
                reply.data?.type ===
                    (git ? "vault-git-done" : "vault-http-done")
            )
                close();
        };
        const timeout = window.setTimeout(close, git ? 125000 : 300000);
        const watch = window.setInterval(() => {
            if (!current(app, user) || !host.isConnected) close();
        }, 250);
        dialog.addEventListener("cancel", (e) => {
            e.preventDefault();
            frame.contentWindow?.postMessage(
                { type: git ? "vault-git-cancel" : "vault-http-cancel" },
                vault,
            );
            window.setTimeout(() => {
                if (dialog.open) close();
            }, 1500);
        });
        window.addEventListener("message", heard);
        dialog.append(frame);
        document.body.append(dialog);
        dialog.showModal();
    });
}
