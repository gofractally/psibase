// What both pages share. The pages ask only this host.
export const $ = (id) => document.getElementById(id);

/** The network's host, with its port: this host without its first label. */
export const root = location.host.slice(location.host.indexOf(".") + 1);
export const rootName = root.replace(/:\d+$/, "");

const APP = /^[a-z][a-z0-9-]{0,17}$/;
/** An app's name, or nothing. */
export const appName = (value) => (typeof value === "string" && APP.test(value) && value !== "vault" && value !== "supervisor" ? value : undefined);
/** A page within a host, or "/". */
export const localPath = (value) => (typeof value === "string" && value.startsWith("/") && !value.startsWith("//") && !value.includes("\\") ? value : "/");

export const TICKET = /^[A-Za-z0-9_-]{16,128}$/;

/** A request of this host, answered in JSON. Throws with the service's words, or plain ones. */
export const api = async (path, body) => {
    let reply;
    try {
        reply = await fetch(path, {
            method: body === undefined ? "GET" : "POST",
            headers: body === undefined ? {} : { "Content-Type": "application/json" },
            body: body === undefined ? undefined : JSON.stringify(body),
            cache: "no-store",
            credentials: "same-origin",
        });
    } catch {
        throw new Error("Could not reach the network. Try again.");
    }
    let said = {};
    try {
        said = await reply.json();
    } catch {
        // Not JSON: only the status says anything.
    }
    if (!reply.ok) throw Object.assign(new Error(typeof said.error === "string" ? said.error : "Something went wrong. Try again."), { status: reply.status, code: said.code });
    return said;
};

export const notice = (text) => {
    $("notice").textContent = text ?? "";
    $("notice").hidden = !text;
};

/** Back to the app the visitor came from, without an account. */
export const appAddress = (app, path) => `${location.protocol}//${app}.${root}${path}`;
