// What both pages share. The pages ask only this host.
export const $ = (id) => document.getElementById(id);

/** The network's host, with its port: this host without its first label. */
// (`location` is absent only where this file is read by its test: test/words.test.mjs.)
const host = globalThis.location?.host ?? "";
export const root = host.slice(host.indexOf(".") + 1);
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

// ------------------------------------------------ what the pages say
//
// Nothing below touches the page.

/** Why the provider sent the visitor back without a sign-in (`provider_error` in the address). */
export const providerErrorWords = (code) =>
    ({
        cancelled: "The sign-in was cancelled.",
        timeout: "That sign-in took too long. Try again.",
        "has-account": 'That sign-in has an account already. Log in with its username. If its passkey is gone, enter the username and choose "Recover it".',
        "other-browser": "This sign-up was started in another browser; start again here.",
    })[typeof code === "string" && PROVIDER_CODES.includes(code) ? code : ""] ?? "That sign-in did not complete. Try again.";

const PROVIDER_CODES = ["cancelled", "timeout", "has-account", "other-browser"];

/** Why a sign-up could not be begun, by the status of the answer; the service's own words where it has no plain ones. */
export const beginErrorWords = (status, said, network) =>
    ({
        400: "This page was reached with an address it cannot use. Start again from the app.",
        403: `${network} isn't creating new accounts right now.`,
        404: "That way of signing up is no longer offered here. Reload this page to see the ways that are.",
    })[[400, 403, 404].includes(status) ? status : 0] ?? (typeof said === "string" && said ? said : "Something went wrong. Try again.");
