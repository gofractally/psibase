/*
 * iOS Safari does not shrink the layout viewport when the on-screen keyboard
 * opens, so `vh`/`dvh` and `position: fixed` keep using the full screen and a
 * centered modal ends up behind the keyboard. The visual viewport is the part
 * actually visible, so we mirror it into CSS variables that the dialog
 * wrappers position against:
 *
 *   --vv-top     offset of the visible area within the layout viewport
 *   --vv-height  height of the visible area
 *
 * Without `visualViewport` the variables are never set and the CSS fallbacks
 * (0px / 100dvh) apply.
 */

const DIALOG_SELECTOR =
    '[data-slot="dialog-content"], [data-slot="alert-dialog-content"]';

export function installVisualViewportVars(): void {
    const vv = window.visualViewport;
    if (!vv) return;

    const root = document.documentElement;
    let frame = 0;
    let lastHeight = vv.height;

    const apply = () => {
        frame = 0;
        root.style.setProperty("--vv-top", `${vv.offsetTop}px`);
        root.style.setProperty("--vv-height", `${vv.height}px`);

        // The keyboard just opened (or grew): keep the focused field visible
        // inside the dialog's own scroll area.
        if (vv.height < lastHeight) {
            const active = document.activeElement;
            if (active instanceof HTMLElement && active.closest(DIALOG_SELECTOR)) {
                active.scrollIntoView({ block: "nearest" });
            }
        }
        lastHeight = vv.height;
    };

    const schedule = () => {
        if (!frame) frame = requestAnimationFrame(apply);
    };

    apply();
    vv.addEventListener("resize", schedule);
    vv.addEventListener("scroll", schedule);
}
