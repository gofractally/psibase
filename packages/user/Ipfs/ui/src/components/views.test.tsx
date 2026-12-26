import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import type { Entry, Upload } from "@/lib/plugin";

import { FileList, labelOf, menuOf } from "./file-list";
import { FolderTree } from "./folder-tree";
import { Landing, NothingThere } from "./landing";
import { SiteBanner } from "./site-banner";
import { UnpinSummary, unpinTitle } from "./unpin-summary";
import { UploadSummary, uploadTitle } from "./upload-summary";
import { UploadsStrip } from "./uploads-strip";

/** What a person reads of some markup: its text, spaces as one space. */
const words = (markup: string) =>
    markup
        .replace(/<[^>]*>/g, " ")
        .replace(/&quot;/g, '"')
        .replace(/&#x27;/g, "'")
        .replace(/&amp;/g, "&")
        .replace(/\s+/g, " ")
        .trim();

const entry = (name: string, kind: string, size: number, content_type = "", encoding = ""): Entry => ({
    name, kind, size, content_type, handle: `id-${name}`, encoding,
});
const SITE = [
    entry("css", "folder", 900),
    entry("img", "folder", 5000),
    entry("index.html", "file", 4198, "text/html"),
    entry("app.js", "file", 217088, "text/javascript"),
    entry("intro.mp4", "file", 40055603, "video/mp4"),
];

/** Words no person is shown (MOCK.md), but for the one menu item. */
const NEVER = /content root|handle|chunk|docroot|\bCID\b|\bpin\b|pinned/i;

describe("the file list", () => {
    it("lists each entry with its size and type", () => {
        const text = words(renderToStaticMarkup(<FileList path="/site" mine entries={SITE} />));
        expect(text).toContain("Name Size Type");
        expect(text).toContain("css folder");
        expect(text).toContain("index.html 4.1 KB web page");
        expect(text).toContain("app.js 212 KB script");
        expect(text).toContain("intro.mp4 38.2 MB video");
    });
    it("says of a file stored compressed that the size is its stored size", () => {
        const entries = [entry("app.js", "file", 61440, "text/javascript", "br"), entry("logo.png", "file", 2048, "image/png")];
        const markup = renderToStaticMarkup(<FileList path="/site" mine entries={entries} />);
        expect(words(markup)).toContain("app.js 60.0 KB stored script");
        expect(words(markup)).toContain("logo.png 2.0 KB image");
        expect(markup).toContain("Stored compressed. This is its stored size; the file itself is larger.");
    });
    it("makes each row reachable by keyboard and labels each menu", () => {
        const markup = renderToStaticMarkup(<FileList path="/site" mine entries={SITE} />);
        expect(markup.match(/<tr tabindex="0"/g)).toHaveLength(SITE.length);
        expect(markup).toContain('aria-label="Actions for index.html"');
        expect(markup).toContain('aria-label="Files in this folder"');
    });
    it("gives your own row the whole menu, in the mock's order", () => {
        expect(menuOf(SITE[2], true).map(labelOf)).toEqual([
            "Download", "Rename", "Move to…", "Make a copy", "Copy link", "Copy link by content", "Unpin",
        ]);
    });
    it("gives somebody else's row only what changes nothing", () => {
        expect(menuOf(SITE[2], false).map(labelOf)).toEqual(["Download", "Copy link", "Copy link by content"]);
        const markup = renderToStaticMarkup(<FileList path="/site" mine={false} entries={SITE} />);
        expect(markup).not.toContain('draggable="true"');
        expect(renderToStaticMarkup(<FileList path="/site" mine entries={SITE} />)).toContain('draggable="true"');
    });
    it("says why something failed under the row that caused it", () => {
        const markup = renderToStaticMarkup(
            <FileList path="/" mine entries={SITE} notes={{ "app.js": { text: "There is already a file of that name.", bad: true } }} />,
        );
        expect(markup).toMatch(/app\.js.*role="alert"[^>]*>There is already a file of that name\./s);
    });
    it("edits a name in place, and shows a row for a new folder", () => {
        const markup = renderToStaticMarkup(<FileList path="/" mine entries={SITE} renaming="app.js" creating />);
        expect(markup).toContain('aria-label="New name for app.js"');
        expect(markup).toContain('aria-label="Name of the new folder"');
    });
    it("uses only the words a person is shown", () => {
        const text = words(renderToStaticMarkup(<FileList path="/site" mine entries={SITE} />));
        expect(text).not.toMatch(NEVER);
        expect(menuOf(SITE[2], true).map(labelOf).filter((label) => label !== "Copy link by content").join(" ")).not.toMatch(NEVER);
    });
});

describe("dialog 2: before an upload", () => {
    const files = [
        { name: "intro-v2.mp4", size: 40055603, replaces: false },
        { name: "logo.png", size: 18432, replaces: false },
        { name: "index.html", size: 4198, replaces: true },
    ];
    const total = files.reduce((sum, file) => sum + file.size, 0);
    it("is titled by what is added and where", () => {
        expect(uploadTitle({ files, target: '"site"' })).toBe('Add 3 files to "site"');
        expect(uploadTitle({ files: files.slice(0, 1), target: "your files" })).toBe("Add 1 file to your files");
        expect(uploadTitle({ files, folder: "mysite", target: '"site"' })).toBe('Add the folder "mysite" to "site"');
    });
    it("says it is reading while the files are read", () => {
        const text = words(renderToStaticMarkup(<UploadSummary target='"site"' files={files} tier={1} read={1} />));
        expect(text).toContain("Reading the files to see what the network already has (1 of 3)");
        expect(text).toContain("index.html 4.1 KB replaces the one there");
        expect(text).toContain("for pages and apps");
        expect(text).toContain("for contracts");
        expect(text).not.toContain("New storage");
    });
    it("shows what is already stored and the new storage; no cost where the network does not charge", () => {
        const cost = { bytes: total - 18245222, billed: false, amount: "0", complete: true };
        const text = words(renderToStaticMarkup(<UploadSummary target='"site"' files={files} tier={0} cost={cost} />));
        expect(text).toContain("Already stored on the network: 17.4 MB (not sent)");
        expect(text).toContain("New storage: 20.8 MB");
        expect(text).not.toContain("ost:");
        expect(text).not.toContain("refunds the price");
    });
    it("kept for pages and apps, says the files' size and the storage counted, and claims nothing is stored already", () => {
        const cost = { bytes: 429, billed: false, amount: "0", complete: true };
        const text = words(renderToStaticMarkup(<UploadSummary target='"site"' files={files} tier={1} cost={cost} />));
        expect(text).toContain("Size of the files: 38.2 MB");
        expect(text).toContain("New storage: 429 bytes");
        expect(text).toContain("a small record of each file, not its size");
        expect(text).not.toContain("Already stored");
    });
    it("says the price is not available yet, and never a raw number", () => {
        const cost = { bytes: 21810381, billed: true, amount: "124830", complete: true };
        const text = words(renderToStaticMarkup(<UploadSummary target='"site"' files={files} tier={1} cost={cost} />));
        expect(text).toContain("Estimated cost: not available yet");
        expect(text).toContain("Unpinning the files later refunds the price of storage on that day, less the network's fee.");
        expect(text).not.toContain("124830");
    });
    it("marks which way of keeping is chosen", () => {
        const pages = renderToStaticMarkup(<UploadSummary target="x" files={files} tier={1} />);
        const contracts = renderToStaticMarkup(<UploadSummary target="x" files={files} tier={0} />);
        expect(pages).toMatch(/<input type="radio" name="tier" checked=""\/>\s*for pages and apps/);
        expect(contracts).toMatch(/<input type="radio" name="tier" checked=""\/>\s*for contracts/);
        expect(words(contracts)).toContain("This costs more");
    });
    it("asks where a dropped folder goes", () => {
        const text = words(
            renderToStaticMarkup(<UploadSummary target='"site"' files={files} folder="mysite" tier={1} replace onReplace={() => {}} />),
        );
        expect(text).toContain('inside "site", as "mysite"');
        expect(text).toContain('in place of everything in "site"');
    });
    it("says why nothing can be sent, in place of the figures", () => {
        const text = words(renderToStaticMarkup(<UploadSummary target="x" files={files} tier={1} fault="This folder would be too large." />));
        expect(text).toContain("This folder would be too large.");
        expect(text).not.toContain("Reading the files");
    });
    it("uses only the words a person is shown", () => {
        const cost = { bytes: 5, billed: true, amount: "1", complete: true };
        expect(words(renderToStaticMarkup(<UploadSummary target="x" files={files} tier={1} cost={cost} />))).not.toMatch(NEVER);
    });
});

describe("dialog 3: before an unpin", () => {
    it("says what leaves, the storage released, and the refund", () => {
        expect(unpinTitle("photos")).toBe('Unpin "photos"?');
        const cost = { bytes: 325058560, billed: true, amount: "1802000", complete: false };
        const text = words(renderToStaticMarkup(<UnpinSummary name="photos" kind="folder" cost={cost} />));
        expect(text).toContain('The folder "photos" and everything in it leave your files.');
        expect(text).toContain("Files that nobody else keeps are removed from the network.");
        // A large folder: "at least".
        expect(text).toContain("Storage released: at least 310 MB");
        // No tokens come back for storage released: it returns to the
        // account's reserved disk (gofractally/psibase#2445).
        expect(text).toContain("The storage released returns to your reserved disk");
        expect(text).toContain("No tokens are paid for it.");
        expect(text).not.toContain("refund");
        expect(text).not.toContain("1802000");
    });
    it("says no 'at least' when the estimate is whole, and no refund where nothing is charged", () => {
        const cost = { bytes: 4198, billed: false, amount: "0", complete: true };
        const text = words(renderToStaticMarkup(<UnpinSummary name="index.html" kind="file" cost={cost} />));
        expect(text).toContain('"index.html" leaves your files.');
        expect(text).toContain("Storage released: 4.1 KB");
        expect(text).not.toContain("at least");
        expect(text).not.toContain("efund");
    });
    it("waits for the estimate", () => {
        expect(words(renderToStaticMarkup(<UnpinSummary name="a" kind="file" />))).toContain("Working out what comes back");
    });
});

describe("the folder tree, the banner and the strip", () => {
    it("draws the folders on the way to the open one, and marks the folder the website is kept in", () => {
        const tree = { "/": ["photos", "site", "site-next"], "/site": ["css", "img"] };
        const markup = renderToStaticMarkup(<FolderTree account="alice" mine tree={tree} path="/site" />);
        const text = words(markup);
        expect(text).toContain("Your files");
        expect(text).toMatch(/photos site website css img site-next/);
        // Where the site is kept, and not that it is shown: what the address shows is the banner's to say.
        expect(text).not.toMatch(/\blive\b/);
        expect(markup).toContain('aria-current="page"');
        expect(words(renderToStaticMarkup(<FolderTree account="bob" mine={false} tree={{ "/": [] }} path="/" />))).toContain("bob's files");
    });
    // ---- the banner: where the website's files are kept, and what the account's address shows ----
    // (`kept`, `shown`: the two ids the plugin read apart. Here "one" and "two" stand for two folders' ids.)
    const location = { protocol: "https:", host: "ipfs.files.lvh.me:8741" };
    const banner = (over: Partial<Parameters<typeof SiteBanner>[0]>) =>
        renderToStaticMarkup(<SiteBanner account="alice" mine location={location} kept="one" shown="" {...over} />);
    /** The opening tag of the element a test id names; empty: it is not drawn. */
    const tagOf = (markup: string, id: string) =>
        (markup.match(/<[a-z]+ [^>]*>/g) ?? []).find((tag) => tag.includes(`data-testid="${id}"`)) ?? "";

    it("says nothing is published where the address shows no pages, and offers the owner Publish", () => {
        const markup = banner({});
        expect(tagOf(markup, "site-banner")).toContain('data-state="none"');
        expect(words(markup)).toContain(
            "This folder keeps the files of your website. Nothing is published: alice.files.lvh.me shows no pages. Publish shows these files there. The address opens the folder's index.html.",
        );
        expect(tagOf(markup, "publish-site")).toContain("<button");
        // (The attribute, not the word: the button's class names have the word in them.)
        expect(tagOf(markup, "publish-site")).not.toMatch(/ disabled=""/);
        // No pages there: no link to them.
        expect(tagOf(markup, "open-site")).toBe("");
        expect(words(markup)).not.toMatch(/\blive\b/);
    });
    it("says the address shows these files where what is kept is what was published, with nothing to press", () => {
        const markup = banner({ shown: "one" });
        expect(tagOf(markup, "site-banner")).toContain('data-state="same"');
        expect(words(markup)).toContain("Published: alice.files.lvh.me shows these files. Open alice.files.lvh.me");
        expect(tagOf(markup, "open-site")).toContain('href="https://alice.files.lvh.me:8741/"');
        expect(tagOf(markup, "publish-site")).toBe("");
    });
    it("says the address shows what was published before where the files are others now, and offers Publish", () => {
        const markup = banner({ kept: "two", shown: "one" });
        expect(tagOf(markup, "site-banner")).toContain('data-state="differs"');
        expect(words(markup)).toContain(
            "Not published as it is now: alice.files.lvh.me shows what was published before. Publish shows these files there instead. Open alice.files.lvh.me",
        );
        expect(tagOf(markup, "open-site")).toContain('href="https://alice.files.lvh.me:8741/"');
        expect(tagOf(markup, "publish-site")).toContain("<button");
    });
    it("says the same three things of somebody else's website, with nothing to press", () => {
        const bob = (kept: string, shown: string) =>
            renderToStaticMarkup(<SiteBanner account="bob" mine={false} location={location} kept={kept} shown={shown} onPublish={() => {}} />);
        expect(words(bob("one", ""))).toContain("This folder keeps the files of bob's website. Nothing is published: bob.files.lvh.me shows no pages.");
        expect(words(bob("one", ""))).not.toContain("Publish shows");
        expect(words(bob("one", "one"))).toContain("Published: bob.files.lvh.me shows these files. Open bob.files.lvh.me");
        expect(words(bob("two", "one"))).toContain(
            "bob.files.lvh.me shows what was published before, not these files as they are now. Open bob.files.lvh.me",
        );
        for (const markup of [bob("one", ""), bob("one", "one"), bob("two", "one")]) expect(tagOf(markup, "publish-site")).toBe("");
    });
    it("offers nothing to publish where no folder was read at site", () => {
        expect(tagOf(banner({ kept: "" }), "publish-site")).toBe("");
    });
    it("shows a publish under way, a refusal in its own words, and another app's question with the one button", () => {
        const going = banner({ publishing: true });
        expect(tagOf(going, "publish-site")).toMatch(/ disabled=""/);
        expect(words(going)).toContain("Publishing…");
        const refused = banner({ note: { text: "You did not allow ipfs to publish the pages of alice." } });
        expect(tagOf(refused, "publish-refused")).toContain('role="alert"');
        expect(words(refused)).toContain("You did not allow ipfs to publish the pages of alice.");
        expect(tagOf(refused, "publish-continue")).toBe("");
        // On a page at the top of its own host: the app's sentence and ONE button beside it.
        const sentence = "Allow ipfs to publish the pages of alice?";
        const asked = banner({ note: { text: sentence, asked: { sentence, hop: "the-supervisors-hop" } } });
        expect(words(asked)).toContain("Allow ipfs to publish the pages of alice? Continue");
        expect(tagOf(asked, "publish-continue")).toContain("<button");
        expect(tagOf(asked, "publish-refused")).toBe("");
        // (The hop is handed to the library on the press; the page draws no address from it.)
        expect(asked).not.toContain("the-supervisors-hop");
        // In the dock the person was asked on the spot and closed the question: no button, and how to be asked again.
        const closed = banner({ note: { text: sentence, asked: { sentence, hop: "" } } });
        expect(words(closed)).toContain(
            "Not published: the question “Allow ipfs to publish the pages of alice?” was not answered. Press Publish to be asked again.",
        );
        expect(tagOf(closed, "publish-continue")).toBe("");
    });
    const upload = (over: Partial<Upload>): Upload => ({
        id: "u1", path: "/site/intro-v2.mp4", size: 40055603, tier: 1, state: "sending",
        hashed: 40055603, stored: 22020096, handle: "x", error: "", encoding: "", stored_size: 40055603, ...over,
    });
    it("counts an upload that is stored compressed in the bytes that are stored, and says so when it is done", () => {
        const going = upload({ path: "/site/app.js", size: 4194304, encoding: "br", stored_size: 1048576, stored: 524288 });
        const done = upload({ id: "u2", path: "/site/b.js", size: 4194304, encoding: "br", stored_size: 1048576, stored: 1048576, state: "done" });
        const rows = [
            { upload: going, name: "/site/app.js", held: true, error: "", busy: true },
            { upload: done, name: "/site/b.js", held: true, error: "", busy: false },
        ];
        const markup = renderToStaticMarkup(<UploadsStrip rows={rows} waiting={[]} />);
        expect(words(markup)).toContain("512 KB of 1.0 MB");
        expect(markup).toMatch(/aria-valuenow="50"|translateX\(-50%\)/);
        expect(words(markup)).toContain("Done, 4.0 MB, stored compressed as 1.0 MB");
    });
    it("shows each upload's progress, and Continue and Cancel after a failure", () => {
        const rows = [
            { upload: upload({}), name: "/site/intro-v2.mp4", held: true, error: "", busy: true },
            {
                upload: upload({ id: "u2", path: "/site/logo.png", size: 18432, stored: 0 }),
                name: "/site/logo.png", held: true, error: "The connection was lost.", busy: false,
            },
        ];
        const markup = renderToStaticMarkup(<UploadsStrip rows={rows} waiting={[]} />);
        const text = words(markup);
        expect(text).toContain("Uploading 2 files");
        expect(text).toContain("21.0 MB of 38.2 MB");
        expect(text).toContain("Could not finish: The connection was lost. Continue Cancel");
        // The one that is going has no Continue.
        expect(text.match(/Continue/g)).toHaveLength(1);
        expect(markup).toContain('aria-label="Cancel the upload of site/intro-v2.mp4"');
    });
    it("is not drawn when nothing is being uploaded", () => {
        expect(renderToStaticMarkup(<UploadsStrip rows={[]} waiting={[]} />)).toBe("");
    });
    it("asks for the file again when the page no longer has it", () => {
        const rows = [{ upload: upload({}), name: "/site/intro-v2.mp4", held: false, error: "", busy: false }];
        expect(words(renderToStaticMarkup(<UploadsStrip rows={rows} waiting={[]} />))).toContain(
            "Choose the file again to continue. Continue Cancel",
        );
    });
});

describe("nothing there, and nobody signed in", () => {
    it("says an account has no such folder", () => {
        expect(words(renderToStaticMarkup(<NothingThere account="bob" mine={false} folder="drafts" />))).toBe(
            `bob has nothing named "drafts" here. Go to bob's files`,
        );
        expect(words(renderToStaticMarkup(<NothingThere account="bob" mine={false} />))).toBe("bob has no files.");
    });
    it("offers to sign in or to look at an account's files", () => {
        const text = words(renderToStaticMarkup(<Landing />));
        expect(text).toContain("Keep files and a website on the network.");
        expect(text).toContain("Sign in to see your files.");
        expect(text).toContain("Or look at an account's files:");
    });
});
