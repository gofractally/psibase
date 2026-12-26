// Home supplies the trusted surface. Only Vault sees the grant and input.
// Supervisor's hidden host must be the one Home made for this session.
import { HOST_FRAME_ID } from "./carry";
import "./http-credential.css";

export function listenForCredentials(supervisor: string, vault: string, current: (app: string, user: string) => boolean) {
    let open = false;
    window.addEventListener("message", (event) => {
        const host = document.getElementById(HOST_FRAME_ID) as HTMLIFrameElement | null;
        if (
            open ||
            !host?.contentWindow ||
            event.source !== host.contentWindow ||
            event.origin !== supervisor ||
            event.data?.type !== "psibase-http-setup"
        )
            return;
        const { ticket, app, user } = event.data;
        if (typeof ticket !== "string" || !/^[a-f0-9]{32}$/.test(ticket) || !current(app, user)) return;
        open = true;
        const dialog = document.createElement("dialog");
        dialog.className = "http-credential";
        dialog.setAttribute("aria-label", "Connect in Vault");
        const frame = document.createElement("iframe");
        frame.title = "Vault connection";
        frame.referrerPolicy = "origin";
        frame.src = vault + "/http-credential.html#" + ticket;
        const close = () => {
            window.removeEventListener("message", heard);
            window.clearTimeout(timeout);
            window.clearInterval(watch);
            dialog.close();
            dialog.remove();
            open = false;
        };
        const heard = (reply: MessageEvent) => {
            if (reply.source === frame.contentWindow && reply.origin === vault && reply.data?.type === "vault-http-done") close();
        };
        const timeout = window.setTimeout(close, 300000);
        const watch = window.setInterval(() => {
            if (!current(app, user) || !host.isConnected) close();
        }, 250);
        dialog.addEventListener("cancel", (e) => {
            e.preventDefault();
            frame.contentWindow?.postMessage({ type: "vault-http-cancel" }, vault);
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
