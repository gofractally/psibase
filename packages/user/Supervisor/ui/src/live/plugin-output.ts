// What an app's plugin returned from `host:home/view`, checked before it
// is used or shown. See home-page.ts for the whole.
//
// RULE enforced here: a plugin's output is another app's data. It is given
// to the node (the query) or to the home page (cards, notices) only in the
// shapes and sizes below; a link is a path inside the app and cannot name
// another site. Anything else is an error of the plugin.
import type { LiveCard, LiveNotice } from "@psibase/common-lib/messaging";

import type { ViewRequest } from "./socket";

const MAX_TEXT = 512;
const MAX_QUERY = 64 * 1024;
const MAX_VIEW = 4 * 1024 * 1024;
const MAX_LINES = 16;
const MAX_NOTICES = 64;

const bad = (what: string): never => {
    throw new Error(`the plugin returned ${what}`);
};
const text = (value: unknown, what: string, max = MAX_TEXT): string =>
    typeof value === "string" && value.length <= max ? value : bad(what);
/** A path inside the app: it cannot name another site. */
const path = (value: unknown, what: string): string =>
    typeof value === "string" && /^\/(?!\/)/.test(value) && !value.includes("\\")
        ? text(value, what)
        : bad(what);
export const viewBytes = (value: unknown): Uint8Array =>
    value instanceof Uint8Array && value.byteLength <= MAX_VIEW
        ? value
        : bad("a view that is not bytes, or too large");

export const checkRequest = (value: any): ViewRequest => ({
    target: path(value?.target, "a query without a path"),
    body: text(value?.body, "a query without a body", MAX_QUERY),
    mask: typeof value.mask === "bigint" ? value.mask : undefined,
    kinds: typeof value.kinds === "number" ? value.kinds : undefined,
});

export const checkCard = (value: any): LiveCard => ({
    title: text(value?.title, "a card without a title"),
    lines: (Array.isArray(value.lines) ? value.lines : bad("a card without lines"))
        .slice(0, MAX_LINES)
        .map((line: any) => ({
            label: text(line?.label, "a card line without a label"),
            value: text(line?.value, "a card line without a value"),
        })),
    link: path(value.link, "a card whose link is not a path"),
});

export const checkApplied = (value: any) => ({
    state: viewBytes(value?.state),
    notices: (Array.isArray(value.notices) ? value.notices : bad("no notices"))
        .slice(0, MAX_NOTICES)
        .map((notice: any) => ({
            title: text(notice?.title, "a notice without a title"),
            text: text(notice?.text, "a notice without a text"),
            link: path(notice?.link, "a notice whose link is not a path"),
        })) as Pick<LiveNotice, "title" | "text" | "link">[],
    restart: value.restart === true,
});
