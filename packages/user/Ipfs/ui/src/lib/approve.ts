// The approval page's pure pieces (../approve.ts, ../../approve.html): what
// its address names, what it says of a request, and the amount the person
// gives. Nothing here touches the document or the plugin.
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { type Unit, amountOf, quotaOf } from "./apps";
import type { GrantRequest } from "./plugin";
import { num, sizeOf } from "./words";

/** Text, and account names the page draws whole (the `@` mark and the one style). */
export type Words = (string | { account: string })[];

/**
 * What `?request=<id>&user=<account>` names. The id only in the form of
 * one (anything else is no request); the account is a hint for one thing,
 * whether the page is open as that account.
 */
export const asked = (search: string): { id?: string; hinted?: string } => {
    const query = new URLSearchParams(search);
    const id = query.get("request") ?? "";
    const user = query.get("user") ?? "";
    return {
        id: /^[A-Za-z0-9_-]{1,64}$/.test(id) ? id : undefined,
        hinted: accountNamePattern.test(user) ? user : undefined,
    };
};

/** The amount the form starts with: what the app asked for, never under 1 KB. */
export const startAmount = (request: Pick<GrantRequest, "bytes">): { amount: string; unit: Unit } =>
    amountOf(num(request.bytes));

/** The bytes the person gives, or why what is typed is not an amount. */
export const chosen = quotaOf;

/**
 * The question, as a grant: who wants what. (The window it is shown in says who asks; it is said here too, for the page by itself.)
 * WHERE THE PERSON IS ADDING THE APP it is the one question of the add: the app, and what it may keep, in one line.
 */
export const asksWords = (request: Pick<GrantRequest, "app"> & Partial<Pick<GrantRequest, "adding" | "bytes">>): Words =>
    request.adding
        ? ["Add ", { account: request.app }, `? It may keep up to ${sizeOf(Math.max(num(request.bytes ?? 0), 0))} in your files.`]
        : [{ account: request.app }, " wants to keep files in your files."];

/** What saying yes means. */
export const meaningWords = (request: Pick<GrantRequest, "app" | "bytes"> & Partial<Pick<GrantRequest, "adding">>): string =>
    request.adding
        ? `It can read and write only its own folder, apps/${request.app}, within that amount; ` +
          "you pay for what it stores as for your own files. If you say no, the app is not added. " +
          "You can change or stop this in Files at any time."
        : `It asks for up to ${sizeOf(Math.max(num(request.bytes), 0))} of your files. ` +
          `It can read and write only its own folder, apps/${request.app}, within that amount; ` +
          "you pay for what it stores as for your own files. You can change or stop this in Files at any time.";

/** What the two buttons say: for an app's own question, and for the one question of adding an app. */
export const buttonWords = (request: Partial<Pick<GrantRequest, "adding">>): { yes: string; no: string } =>
    request.adding ? { yes: "Add app", no: "Don't add" } : { yes: "Allow", no: "Don't allow" };

/**
 * The bytes a yes gives. An app's own question: what the person typed (`chosen`). THE QUESTION OF ADDING AN APP:
 * exactly what was shown, whatever is in the form (it shows no amount to change; the plugin takes no other number).
 */
export const givenBy = (request: Pick<GrantRequest, "bytes"> & Partial<Pick<GrantRequest, "adding">>, typed: string, unit: Unit): { bytes: number } | { fault: string } =>
    request.adding ? { bytes: num(request.bytes) } : quotaOf(typed, unit);

/** What its folder holds already, and from whose page it asked, where either is worth a line. */
export const alsoWords = (request: Pick<GrantRequest, "app" | "origin" | "used">): Words => {
    const out: Words = [];
    if (num(request.used) > 0) out.push(`Its folder holds ${sizeOf(num(request.used))} now. `);
    if (request.origin && request.origin !== request.app) out.push("It asked while you were using ", { account: request.origin }, ".");
    return out;
};

/** What is said once the answer is kept. `adding`: it was the question of adding the app, and the app store goes on from here. */
export const answeredWords = (app: string, allow: boolean, quota: number, adding = false): { title: string; text: Words } =>
    adding
        ? allow
            ? { title: "Adding it", text: [{ account: app }, ` is added with up to ${sizeOf(quota)} of your files. You can change or stop this in Files.`] }
            : { title: "Not added", text: [{ account: app }, " was not added and keeps no files for you."] }
        : allow
        ? { title: "Allowed", text: [{ account: app }, ` may keep up to ${sizeOf(quota)} in your files. You can change or stop this in Files.`] }
        : { title: "Not allowed", text: [{ account: app }, " keeps no files for you. You can change this in Files."] };

/** An app's own site on this network: this host with the app's name in place of this app's. */
export const siteOf = (app: string, location: { protocol: string; host: string }): string =>
    `${location.protocol}//${app}.${location.host.slice(location.host.indexOf(".") + 1)}/`;
