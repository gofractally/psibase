// What an app's plugin returned from `host:home/view`, checked before it
// is used or shown. See home-page.ts for the whole.
//
// RULE enforced here: a plugin's output is another app's data. It is given
// to the node (the query) or to the page (cards, notices) only in the
// shapes and sizes below. Anything else is an error of the plugin, and of
// that plugin alone: in particular a query the node would refuse is never
// sent, because the node answers a message it cannot accept by closing the
// socket, which would cost every other app its subscription.
import type { LiveCard, LiveNotice } from "@psibase/common-lib/messaging";

import type { ViewRequest } from "./socket";

const MAX_TEXT = 512;
const MAX_VIEW = 4 * 1024 * 1024;
const MAX_LINES = 16;
const MAX_NOTICES = 64;

// The node's event service (packages/local/XEvents) closes the socket on a
// query whose `target` is over 2048 bytes or whose `body` is over 64 KiB.
// The same bounds are checked here first, so that a bad query fails its
// own app and does not cost every other app its subscriptions.
const MAX_TARGET = 2048;
const MAX_QUERY = 64 * 1024;
/** psibase::eventTypeBits: a service has at most 56 events, one bit each. */
const EVENT_BITS = (1n << 56n) - 1n;
/** The kinds there are (psibase::EventKind): 1 UI, 2 history. */
const KNOWN_KINDS = 1 | 2;

/** Thrown for anything a plugin returned that cannot be used. */
export class BadOutput extends Error {
    constructor(what: string) {
        super(`the plugin returned ${what}`);
    }
}
const bad = (what: string): never => {
    throw new BadOutput(what);
};

// Measured in UTF-8 bytes, as the node measures a query: a string of `max`
// characters can be several times `max` bytes.
const bytes = new TextEncoder();
const text = (value: unknown, what: string, max = MAX_TEXT): string =>
    typeof value === "string" && value.length <= max && bytes.encode(value).length <= max
        ? value
        : bad(what);

/**
 * A path inside the app: it cannot name another site. It starts with one
 * "/", not two, and holds no backslash, no whitespace and no control
 * character: a browser drops tab, CR and LF when it reads a URL, so
 * "/\t/host" would become "//host", which is another site.
 *
 * WHOEVER MAKES A LINK OF THIS must build it as the app's origin followed
 * by this path (origin + path), and never resolve it as a relative
 * reference against anything.
 */
const path = (value: unknown, what: string, max = MAX_TEXT): string =>
    typeof value === "string" &&
    /^\/(?!\/)/.test(value) &&
    // eslint-disable-next-line no-control-regex
    !/[\x00-\x20\x7f\\]/.test(value)
        ? text(value, what, max)
        : bad(what);

export const viewBytes = (value: unknown): Uint8Array =>
    value instanceof Uint8Array && value.byteLength <= MAX_VIEW
        ? value
        : bad("a view that is not bytes, or too large");

/** `none` of the interface: absent. */
const absent = (value: unknown) => value === undefined || value === null;

/** The query a plugin wants sent, only if the node will accept it. */
export const checkRequest = (value: any): ViewRequest => {
    const target = path(value?.target, "a query without a path", MAX_TARGET);
    const body = text(value?.body, "a query without a body", MAX_QUERY);
    const { mask, kinds } = value;
    // Which events: bits of the low 56 only.
    if (!absent(mask) && !(typeof mask === "bigint" && mask >= 0n && mask <= EVENT_BITS))
        bad("a mask that is not 56 bits");
    // Which kinds: a small integer made of the known kind bits only.
    if (!absent(kinds) && !(Number.isInteger(kinds) && kinds > 0 && (kinds & ~KNOWN_KINDS) === 0))
        bad("kinds that are not known");
    return { target, body, mask: mask ?? undefined, kinds: kinds ?? undefined };
};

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
