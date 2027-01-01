// THE SHARED `Avatar` (packages/shared-ui: components/avatar.tsx, hooks/use-avatar.ts, lib/pictures.ts), drawn in
// happy-dom as it is, inside a react-query client as every page has one. What is played: `fetch` (every address it
// is given is written down; `/common/chainid` answers the chain's id; anything else is answered as a profiles
// service that HAS a picture for the account would answer) and `Image` (every address a script gives one is
// written down).
// The test is here because shared-ui has no test tools of its own: this package resolves `@shared` and has React,
// happy-dom and vitest (see vitest.config.mts), and a file under src/ is type-checked with the package.
//
// THE FAULT THIS HOLDS OFF. Whether an account has a picture is a question: a POST to the profiles service's
// `/graphql`, and then an `Image` made by script to see whether the file is there. Asked by the component that
// draws the picture, it is asked wherever an account is drawn, on every page, for accounts that mostly have none.
//
// Held here: THE PICTURE IS DATA. A page that has the account's profile hands in `picture` (its path on the
// profiles service's site; empty: none) and `pictureBlock` (the block it was last seen to change in; 0: not seen to
// change), and the picture is drawn from them. A page that hands nothing in has the generated picture drawn.
// Nobody is asked whether there is a picture and no `Image` is made by script. The one request is the chain's id,
// which the generated picture is made from, and only while an account is given.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactElement, act, createElement } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Avatar } from "@shared/components/avatar";
import { useAvatar } from "@shared/hooks/use-avatar";
import { generateAvatar } from "@shared/lib/create-identicon";
import { pictureAddress } from "@shared/lib/pictures";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** The page: an app's own address on a sample network. */
const PAGE = "https://shop.network.test";
const CHAIN = "a-sample-chain-id";
const CHAIN_ID = "/common/chainid";
/** Where alice's picture is asked for: through the page's own host. */
const PICTURE = `${PAGE}/proxy/profiles/avatar/alice`;

/** Every address `fetch` was given, and every address a script gave an `Image`. */
let asked: string[] = [];
let images: string[] = [];
let client: QueryClient;
let root: Root | null = null;
let was = "";
const happy = () => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;

beforeEach(() => {
    asked = [];
    images = [];
    was = window.location.href;
    happy().setURL(`${PAGE}/`);
    vi.stubGlobal("fetch", async (input: unknown) => {
        const url = String(input);
        asked.push(url);
        return { ok: true, json: async () => (url === CHAIN_ID ? CHAIN : { data: { avatar: "/avatar/alice" } }) };
    });
    vi.stubGlobal(
        "Image",
        class {
            set src(url: string) {
                images.push(url);
            }
        },
    );
    client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    client.clear();
    document.body.innerHTML = "";
    happy().setURL(was);
});

/** Puts `what` on the page, inside the page's query client. */
const show = async (what: ReactElement) => {
    if (!root) {
        const host = document.createElement("div");
        document.body.append(host);
        root = createRoot(host);
    }
    await act(async () => root!.render(createElement(QueryClientProvider, { client }, what)));
};
/** Draws the picture; called again, it is the same component drawn again with other values. */
const draw = (props: Parameters<typeof Avatar>[0]) => show(createElement(Avatar, props));
const image = () => document.querySelector<HTMLImageElement>("img");
/** The address of the picture that is drawn; null: none is (the chain's id has not come yet). */
const drawn = () => image()?.getAttribute("src") ?? null;
/** What was asked besides the chain's id. */
const questions = () => asked.filter((url) => url !== CHAIN_ID);
/** Waits, a little at a time and each time letting React draw, until `holds` does: at most 4 seconds. */
const until = async (holds: () => boolean) => {
    for (let waited = 0; waited < 4000 && !holds(); waited += 20) await act(async () => new Promise<void>((done) => setTimeout(done, 20)));
};
/** What the hook answers for what it was given, once nothing more is on its way (the chain's id has come). */
const answers = async (given: Parameters<typeof useAvatar>[0]) => {
    let answer: ReturnType<typeof useAvatar> | undefined;
    const Asks = () => {
        answer = useAvatar(given);
        return null;
    };
    await show(createElement(Asks));
    await until(() => answer?.isLoading === false);
    return answer;
};

describe("the shared Avatar: the picture is data", () => {
    it("no picture handed in: the generated picture, made from the chain's id and the account's name; nobody is asked whether there is a picture, and no Image is made by script", async () => {
        await draw({ account: "alice" });
        await until(() => drawn() !== null);
        expect(drawn()).toBe(generateAvatar(CHAIN, "alice"));
        expect(questions()).toEqual([]);
        expect(images).toEqual([]);
    });

    it("the generated picture is of the kind that was asked for", async () => {
        await draw({ account: "alice", type: "glass" });
        await until(() => drawn() !== null);
        expect(drawn()).toBe(generateAvatar(CHAIN, "alice", "glass"));
    });

    it("no account: nothing is asked at all, the chain's id neither", async () => {
        await draw({ account: null });
        expect(asked).toEqual([]);
    });

    // (bob, and not alice again: a question about an account is asked once in a page's life, lib/pictures.ts `once`,
    // so one about alice that the case above had seen would not be asked a second time here.)
    it("a picture handed in is drawn from its path, through the page's own host; while its block is 0, or not given, the address is the plain one; nobody is asked anything for it, and no Image is made by script", async () => {
        await draw({ account: "bob", picture: "/avatar/bob", pictureBlock: 0 });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/avatar/bob`);
        await draw({ account: "bob", picture: "/avatar/bob" });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/avatar/bob`);
        expect(questions()).toEqual([]);
        expect(images).toEqual([]);
    });

    it("a block that is not 0 is in the address, and another block is another address", async () => {
        await draw({ account: "alice", picture: "/avatar/alice", pictureBlock: 812 });
        expect(drawn()).toBe(`${PICTURE}?v=812`);
        await draw({ account: "alice", picture: "/avatar/alice", pictureBlock: 900 });
        expect(drawn()).toBe(`${PICTURE}?v=900`);
    });

    // EACH PART OF THE HANDED PATH IS WRITTEN AS AN ADDRESS WRITES IT (lib/pictures.ts `pictureAddress`).
    it("an account whose name does not fit its number: its picture's path ends in `#` and thirteen characters, and the `#` is written `%23`, so that the address does not end before it; without a block and with one", async () => {
        await draw({ account: "tkbznonku", picture: "/avatar/#lahl5g6q6hxia" });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/avatar/%23lahl5g6q6hxia`);
        await draw({ account: "tkbznonku", picture: "/avatar/#lahl5g6q6hxia", pictureBlock: 812 });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/avatar/%23lahl5g6q6hxia?v=812`);
    });

    it("a `?`, a `%` and a space in a part are written encoded: nothing handed in becomes a query or a second encoding, and the block is the address's one query", async () => {
        await draw({ account: "alice", picture: "/avatar/a?v=9&b%41 c", pictureBlock: 812 });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/avatar/a%3Fv%3D9%26b%2541%20c?v=812`);
    });

    it("a path of several parts, of letters, digits and `-`, `.`, `_`, `~`, is the address it was: each `/` between the parts stays, and nothing of it is rewritten", async () => {
        await draw({ account: "alice", picture: "/pictures/large/alice-b.1_x~y.png", pictureBlock: 812 });
        expect(drawn()).toBe(`${PAGE}/proxy/profiles/pictures/large/alice-b.1_x~y.png?v=812`);
    });

    // (Which texts have no address: the cases of `pictureAddress` below, and picture-path.test.ts beside this file.
    // Asked of the hook itself: a picture with no address, drawn, would show the generated one too once the chain's
    // id has come, whatever the hook called it.)
    it("what was handed in has no address (a part that cannot be written as one: one half of a character pair, alone): the hook answers as for an account that has no picture, the generated one, and not a picture without an address; nothing is thrown", async () => {
        const generated = generateAvatar(CHAIN, "alice");
        expect(await answers({ account: "alice", picture: "/avatar/\ud800", pictureBlock: 812 })).toEqual({ avatarSrc: generated, fallbackSrc: generated, type: "generated", isLoading: false });
    });

    it("an empty path is no picture: the generated one is drawn", async () => {
        await draw({ account: "alice", picture: "", pictureBlock: 812 });
        await until(() => drawn() !== null);
        expect(drawn()).toBe(generateAvatar(CHAIN, "alice"));
    });

    it("a picture whose file is not there after all: the generated picture in its place, and the caller's own `onError` is told; the picture of another block is tried", async () => {
        let told = 0;
        const props = { account: "alice", picture: "/avatar/alice", pictureBlock: 812, onError: () => void told++ };
        await draw(props);
        await act(async () => void image()!.dispatchEvent(new Event("error")));
        await until(() => drawn() === generateAvatar(CHAIN, "alice"));
        expect(drawn()).toBe(generateAvatar(CHAIN, "alice"));
        expect(told).toBe(1);
        await draw({ ...props, pictureBlock: 900 });
        expect(drawn()).toBe(`${PICTURE}?v=900`);
    });
});

// THE ADDRESS ITSELF (lib/pictures.ts `pictureAddress`): the path as lib/picture-path.ts writes it (that file's own
// cases: picture-path.test.ts, beside this file), under the profiles service's site AS THIS PAGE ASKS IT, and held
// to the address that was written. On both roads of `proxyUrl` (common-lib): an app's page asks through its own
// host (`/proxy/profiles/...`), and a page of the node's own (`x-admin`) asks the profiles service's host itself.
describe("a picture's address, as the page asks the profiles service for it", () => {
    const ALICE = "/avatar/alice";
    const BLOCK = 812;
    /** A page, and the profiles service's site as that page asks it: what a picture's path is written under. */
    const ROADS: [name: string, page: string, door: string][] = [
        ["an app's page, through its own host", PAGE, `${PAGE}/proxy/profiles`],
        ["a page of the node's own, at the service's own host", "https://x-admin.network.test", "https://profiles.network.test"],
    ];

    describe.each(ROADS)("from %s", (_name, page, door) => {
        beforeEach(() => happy().setURL(`${page}/`));

        it("the site, and under it the written path with its block", () => {
            expect(pictureAddress(ALICE, BLOCK)).toBe(`${door}${ALICE}?v=${BLOCK}`);
        });

        it("a part `..`, which a browser resolves away, would be asked at another place than it was written under: NO ADDRESS", () => {
            expect(pictureAddress("/../tokens/x", BLOCK)).toBeUndefined();
        });
    });

    it("text that is no path of a picture (two slashes at its start) is written into nothing: NO ADDRESS", () => {
        expect(pictureAddress("//host/x", BLOCK)).toBeUndefined();
    });
});
