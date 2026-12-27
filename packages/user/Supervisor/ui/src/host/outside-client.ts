// The `/host.html` frame's side of an outside request (gofractally/psibase#2456):
// it does not make the request itself (its own policy does not allow it, on
// purpose: ../outside-frame.ts says why). It keeps one hidden child frame,
// `/outside.html`, and hands it each request the host has checked. The child
// checks the user's list again by itself.
//
// THE TWO SPEAK OVER A PORT OF THE CHILD'S MAKING (outside.ts, "the two frames' words to each other", says why:
// an engine was seen to report the wrong window as the source of a later message between two windows of one
// origin). The child's first message, to this window, brings the port; it is taken from this frame's own child
// of this frame's own origin and from nobody else, and it is the one message whose source is looked at.
import { failure } from "./failure";
import { OUTSIDE_TIMEOUT_MS, type OutsideAsk, type OutsideReady, type OutsideRequest, type OutsideResponse } from "./outside";

/** For whom a request is made: the user's list is read under these four. */
export type OutsideFor = { chain: string; user: string; app: string; via: string };
export type OutsideDoor = (request: OutsideRequest, who: OutsideFor) => Promise<OutsideResponse>;

/** How long the child frame has to load and say it is ready. */
const READY_MS = 10_000;
/** The child's own time for the exchange, and a little for the two messages. */
const ANSWER_MS = OUTSIDE_TIMEOUT_MS + 5_000;

export type OutsideWindow = {
    document: Pick<Document, "createElement"> & { body: Pick<HTMLElement, "appendChild"> };
    location: { origin: string };
    addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
    setTimeout(run: () => void, ms: number): unknown;
    clearTimeout(handle: unknown): void;
};

export const outsideDoor = (win: OutsideWindow = window as unknown as OutsideWindow): OutsideDoor => {
    let child: Promise<MessagePort> | undefined;
    let frame: HTMLIFrameElement | undefined;
    let last = 0;
    const waiting = new Map<number, { resolve(v: OutsideResponse): void; reject(e: Error): void; timer: unknown }>();
    let ready: ((port: MessagePort) => void) | undefined;

    // THE CHILD'S ONE MESSAGE TO THIS WINDOW: it is there, and this is its port. Only the child, only of this origin.
    win.addEventListener("message", (event) => {
        if (!frame || event.source !== frame.contentWindow || event.origin !== win.location.origin) return;
        const said = event.data as Partial<OutsideReady> | null;
        const port = event.ports?.[0];
        if (!said || said.psibaseOutside !== 1 || said.ready !== true || !port) return;
        ready?.(port);
    });

    /** An answer, on the child's port: it goes to the request of its number. */
    const answered = (event: MessageEvent) => {
        // (`OutsideSaid`, as whatever came may or may not be it.)
        const said = event.data as { n?: unknown; ok?: unknown; answer?: OutsideResponse; error?: unknown } | null;
        const asked = said ? waiting.get(Number(said.n)) : undefined;
        if (!said || !asked) return;
        waiting.delete(Number(said.n));
        win.clearTimeout(asked.timer);
        const a = said.answer;
        if (said.ok === true && a && Number.isInteger(a.status) && typeof a.contentType === "string" && a.body instanceof Uint8Array)
            asked.resolve({ status: a.status, contentType: a.contentType, body: a.body });
        else asked.reject(new Error(typeof said.error === "string" ? said.error : failure("host", "the outside request gave no answer")));
    };

    const open = () =>
        (child ??= new Promise<MessagePort>((resolve, reject) => {
            const made = win.document.createElement("iframe") as HTMLIFrameElement;
            made.hidden = true;
            made.setAttribute("aria-hidden", "true");
            const timer = win.setTimeout(() => {
                child = undefined;
                frame = undefined;
                made.remove?.();
                reject(new Error(failure("host", "the supervisor's page for outside requests did not load")));
            }, READY_MS);
            ready = (port) => {
                win.clearTimeout(timer);
                port.onmessage = answered;
                resolve(port);
            };
            frame = made;
            made.src = "/outside.html";
            win.document.body.appendChild(made);
        }));

    return async (request, who) => {
        const port = await open();
        return new Promise<OutsideResponse>((resolve, reject) => {
            const n = ++last;
            const timer = win.setTimeout(() => {
                waiting.delete(n);
                reject(new Error(failure("host", `${request.host} did not answer in time`)));
            }, ANSWER_MS);
            waiting.set(n, { resolve, reject, timer });
            port.postMessage({ n, ...who, request } satisfies OutsideAsk);
        });
    };
};
