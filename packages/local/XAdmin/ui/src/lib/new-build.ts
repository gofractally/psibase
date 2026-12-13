// AN OPEN TAB LEARNS THAT THE NODE NOW SERVES ANOTHER BUILD OF THIS PAGE
// (gofractally/psibase#2529).
//
// The entry document is never cached and its scripts are named by their
// content, so a reload always gets the build the node serves. A tab left
// open never reloads by itself: after the node is started again on a new
// admin package it goes on running the old pages.
//
// So the page keeps THE NAME OF ITS OWN ENTRY SCRIPT, read once at its load,
// and asks its own host for the entry document as it is served now (one
// small request, never from a cache): another name there is another build.
// It asks only while the document is visible. Then:
//
//   on the sign-in screens, or with nothing typed in a form     reload at once
//   otherwise                                                   one line with a Reload button,
//                                                               and reload at the next navigation
//   while the page holds work a reload would lose (a boot)      the line only
//
// An answer that is not the page (a node starting, an error page) and no
// answer at all say nothing: the node is asked again at the next cause.
//
// Nothing here reads `window`: the page gives what it needs
// (src/lib/new-build-page.ts), a test its own (test/new-build.test.mjs).

/** The entry script a document of this page names: the `src` of its module script. */
export const entryOf = (html: string): string | undefined => {
    for (const [tag] of html.matchAll(/<script\b[^>]*>/gi)) {
        if (!/\btype\s*=\s*["']?module["']?/i.test(tag)) continue;
        const src = /\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i.exec(tag);
        if (src) return src[1] ?? src[2] ?? src[3];
    }
    return undefined;
};

export interface NewBuildOptions {
    /** The page's own entry script. Called ONCE, now. */
    readOwn: () => string | undefined;
    /** The entry document as the page's own host serves it now, past every cache. */
    fetchDocument: () => Promise<string>;
    visible: () => boolean;
    /** A sign-in screen is up: nothing of the admin pages to lose. */
    locked: () => boolean;
    /** Something was typed in a form since the last navigation. */
    dirty: () => boolean;
    /** The page holds work a reload would lose. */
    held: () => boolean;
    reload: () => void;
    /** The page is stale and was not reloaded: the line is to be shown. */
    onStale?: () => void;
    now?: () => number;
    /** Causes closer than this are one request. */
    gap?: number;
}

export const newBuildWatch = ({ readOwn, fetchDocument, visible, locked, dirty, held, reload, onStale, now = () => Date.now(), gap = 2000 }: NewBuildOptions) => {
    const own = readOwn();
    let stale = false;
    let shown = false;
    let asking: Promise<void> | undefined;
    let last = -Infinity;

    const act = () => {
        if (!held() && (locked() || !dirty())) return reload();
        if (!shown) {
            shown = true;
            onStale?.();
        }
    };

    const ask = async () => {
        let html: string;
        try {
            html = await fetchDocument();
        } catch {
            return;
        }
        const served = entryOf(html);
        if (served === undefined || served === own) return;
        stale = true;
        act();
    };

    return {
        /** A cause to ask: the tab is looked at again, a request failed as it does when a node is started again, the timer. */
        check: async (): Promise<void> => {
            if (own === undefined || !visible()) return;
            if (stale) return act();
            if (asking) return asking;
            if (now() - last < gap) return;
            last = now();
            asking = ask().finally(() => (asking = undefined));
            return asking;
        },
        /** The pages went to another address: nothing typed is left to lose. */
        navigated: () => {
            if (stale && !held()) reload();
        },
        stale: () => stale,
    };
};

export type NewBuildWatch = ReturnType<typeof newBuildWatch>;
