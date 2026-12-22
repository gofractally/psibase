// @vitest-environment happy-dom
// useLive: an answer belongs to the query that gave it. A query that was stopped has none: opened again under the
// same name it starts with nothing, never with what the one before it last said. (Met by the node walk, 2026-12-20:
// the new-market sheet, opened a second time, said for a moment what the wallet held when it was first opened.)
//
// THE SOURCE HERE ANSWERS WHEN IT IS TOLD TO, as a node does: not at the moment it is asked. (The dummy hooks answer
// at once, which is why the page's own tests never saw the moment between.)
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, expect, it } from "vitest";

import type { Live } from "../hooks";
import { useLive } from "./use";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    drawn.length = 0;
});

/** A source of answers, each handed over when the test says so. `asked`: every handler it was opened with; `stopped`: how many were stopped. */
const source = () => {
    const made = { asked: [] as ((value: number) => void)[], stopped: 0 };
    const live: Live<number> = (handler) => {
        made.asked.push(handler);
        return () => void (made.stopped += 1);
    };
    return { made, live };
};
/** Everything the view drew, in order: the query's name and what it said under it (one entry a render). */
const drawn: string[] = [];
function View({ name, live }: { name: string; live: Live<number> | null }) {
    const value = useLive(name, live ? () => live : null);
    const says = value === undefined ? "nothing" : String(value);
    drawn.push(`${name}=${says}`);
    return <span id="says">{says}</span>;
}
const draw = async (name: string, live: Live<number> | null) => {
    if (!root) {
        document.body.innerHTML = '<div id="root"></div>';
        root = createRoot(document.getElementById("root")!);
    }
    await act(async () => root!.render(<View name={name} live={live} />));
    return document.querySelector("#says")?.textContent;
};

it("a query stopped and opened again under the same name says nothing until its own answer comes", async () => {
    const { made, live } = source();
    expect(await draw("listed:alice", live)).toBe("nothing");
    await act(async () => made.asked[0](5000));
    expect(document.querySelector("#says")?.textContent).toBe("5000");
    // Closed (the sheet is put away): the query is stopped, and nothing is said.
    expect([await draw("listed:alice", null), made.stopped]).toEqual(["nothing", 1]);
    // Opened again: it is asked anew, and until that answer comes the one before is NOT said.
    expect([await draw("listed:alice", live), made.asked.length]).toEqual(["nothing", 2]);
    // (What the stopped query hands over late is nobody's, though the name is the same.)
    await act(async () => made.asked[0](5001));
    expect(document.querySelector("#says")?.textContent).toBe("nothing");
    await act(async () => made.asked[1](4990));
    expect(document.querySelector("#says")?.textContent).toBe("4990");
});

it("the answer of the query before is not the next one's: another name says nothing until its own answer comes", async () => {
    const { made, live } = source();
    await draw("orders:alice", live);
    await act(async () => made.asked[0](7));
    expect(document.querySelector("#says")?.textContent).toBe("7");
    expect([await draw("orders:bob", live), made.stopped, made.asked.length]).toEqual(["nothing", 1, 2]);
    // (Not for one render either: under the new name the answer of the old one was never drawn.)
    expect([...new Set(drawn.filter((line) => line.startsWith("orders:bob=")))]).toEqual(["orders:bob=nothing"]);
    // (An answer that the stopped query hands over late is nobody's.)
    await act(async () => made.asked[0](8));
    expect(document.querySelector("#says")?.textContent).toBe("nothing");
    await act(async () => made.asked[1](3));
    expect(document.querySelector("#says")?.textContent).toBe("3");
});
