/**
 * THE SHEET'S HEIGHT (dock.css `#ask`, `--ask-h`). The page in the sheet is another app's, of another origin: the dock
 * cannot measure it, so the page says how tall it is (common-lib `dock.ts`, the `height` message every page under the
 * dock already sends) and the sheet's body is made that tall, so that nothing scrolls in the ordinary case.
 *
 * WHAT A PAGE SAYS IS NOT TRUSTED TO BE SENSIBLE: only a finite number above zero is taken, rounded up to a whole
 * pixel and held between `least` and `most`. Anything else leaves the sheet as it is. (The stage's own height caps
 * the sheet in the style sheet: a page taller than the room under the bar scrolls inside its frame.)
 */
export const ASK_SHEET = { least: 160, most: 4000 } as const;

export const sheetHeight = (said: unknown): number | undefined =>
    typeof said === "number" && Number.isFinite(said) && said > 0 ? Math.min(Math.max(Math.ceil(said), ASK_SHEET.least), ASK_SHEET.most) : undefined;
