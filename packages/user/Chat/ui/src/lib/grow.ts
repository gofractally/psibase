// THE MESSAGE FIELD GROWS WITH WHAT IS WRITTEN IN IT, up to the most its
// style allows (chat.css `.composer textarea`: `max-height`). The style
// asks the browser for that (`field-sizing: content`); a browser that does
// not know the property (WebKit before Safari 26, so most phones) keeps
// the field one line high, and there the height is set here instead.

/** As much of a field as is measured and set. */
export type Grows = { style: { height: string }; scrollHeight: number; offsetHeight: number; clientHeight: number };
/** As much of its computed style as is read. */
export type Box = { boxSizing: string; paddingTop: string; paddingBottom: string };

/** Whether the browser sizes a field to its content by itself. */
export const sizesItself = (): boolean => typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("field-sizing", "content");

/** Sets `field`'s height to what its text needs. `native`: the browser does it, and nothing is set. */
export const growToFit = (field: Grows, box: Box, native = sizesItself()): void => {
    if (native) return;
    // (Measured at its natural height: a field that was tall and is emptied becomes small again.)
    field.style.height = "auto";
    const border = field.offsetHeight - field.clientHeight;
    const padding = (parseFloat(box.paddingTop) || 0) + (parseFloat(box.paddingBottom) || 0);
    // `scrollHeight` is the text and the padding: a border-box height has the border too, a content-box height neither.
    field.style.height = `${box.boxSizing === "border-box" ? field.scrollHeight + border : field.scrollHeight - padding}px`;
};
