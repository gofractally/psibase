// SHOWN TO THE PERSON OR NOT is the dock's word (common-lib `dock.visible`, `dock.onVisibility`; DOCK-APPS.md
// section 12), never the document's: behind another app of the dock the document still says "visible".

/** What is asked of the dock (common-lib's `dock`); a test gives another. */
export interface Shown {
    visible(): boolean;
    onVisibility(handler: (visible: boolean) => void): () => void;
}

/** Resolves at once while the page is shown; otherwise when it is next shown. For work that repeats: awaited before each turn. */
export const whenShown = (page: Shown): Promise<void> =>
    new Promise<void>((resolve) => {
        if (page.visible()) return resolve();
        const stop = page.onVisibility((visible) => {
            if (!visible) return;
            stop();
            resolve();
        });
    });
