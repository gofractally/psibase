// THE MINER STOPS WHILE ITS PAGE IS NOT SHOWN TO THE PERSON, and goes on
// when it is shown again (packages/user/Supervisor/DOCK-APPS.md, "Shown or
// not"). Whether the page is shown is the DOCK's word (`dock.visible`,
// `dock.onVisibility` of common-lib): the document's own
// (`document.hidden`, `visibilitychange`) is about the tab, and says
// "visible" in a frame the dock keeps behind another app.

/** The dock's helper, as much of it as is asked here. */
export interface Shown {
    onVisibility(handler: (visible: boolean) => void): () => void;
}

/** The miner, as the page's hook holds it. */
export interface Pausable {
    /** The person pressed Start and has not pressed Stop. */
    wanted(): boolean;
    /** The person chose to keep going while the page is not looked at. */
    keepGoing(): boolean;
    running(): boolean;
    pause(): void;
    resume(): void;
}

/**
 * Follows the page's being shown: hidden, a miner that is wanted is paused
 * unless the person chose to keep going; shown again, one that is wanted
 * and not running is resumed. Returns what ends the following.
 */
export const pauseWhileHidden = (page: Shown, miner: Pausable): (() => void) =>
    page.onVisibility((visible) => {
        if (!miner.wanted()) return;
        if (!visible && !miner.keepGoing()) miner.pause();
        else if (!miner.running()) miner.resume();
    });
