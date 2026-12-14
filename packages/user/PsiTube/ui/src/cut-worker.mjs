// THE CUTTER'S OWN THREAD (`cutting.mjs` starts it and ends it): the file is read and cut here, so that a file that
// makes the reading slow, or never end, does not stop the page; the page ends this thread when it stops answering.
// One file a thread. It is told `{ file, span }`; it says `{ init }`, then `{ segment, duration_ms, n, of }` for each (and
// waits for `{ taken }` after each before making the next), then `{ done }`; or `{ refused: { code, about } }`; or
// `{ failed }`, a fault that is not the file's.
import * as lib from "../vendor/mp4box/mp4box.all.mjs";
import { cut, Refusal } from "./cut.mjs";

let taken = null;
const hand = (message, bytes) =>
    new Promise((done) => {
        taken = done;
        postMessage(message, [bytes.buffer]);
    });

addEventListener("message", async ({ data }) => {
    if (data.taken) return taken?.();
    const file = data.file;
    const read = async (at, length) => new Uint8Array(await file.slice(at, at + length).arrayBuffer());
    try {
        const said = await cut(lib, read, file.size, {
            init: (bytes) => hand({ init: bytes }, bytes),
            segment: (bytes, duration_ms, n, of) => hand({ segment: bytes, duration_ms, n, of }, bytes),
        }, { span: data.span === true });
        postMessage({ done: said });
    } catch (error) {
        postMessage(error instanceof Refusal ? { refused: { code: error.code, about: error.about } } : { failed: String(error?.message ?? error) });
    }
});
