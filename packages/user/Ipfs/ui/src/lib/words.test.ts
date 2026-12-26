import { describe, expect, it } from "vitest";

import addressNames from "../../../vectors/address-names.json";
import {
    askedOf,
    copyName,
    folderAddress,
    inAddress,
    join,
    kindOf,
    linkByContent,
    linkByName,
    nameFault,
    nameOf,
    parentOf,
    pathFault,
    placeOf,
    priceOf,
    linkBytes,
    roomFault,
    siteLine,
    siteOf,
    siteState,
    sizeOf,
    why,
    within,
} from "./words";

const entry = (name: string, size: number, content_type = "", kind = "file") => ({
    name, kind, size, content_type, handle: "bafyexample", encoding: "",
});

describe("the page's addresses", () => {
    it("reads the account and the folder from /@<account>/<path>", () => {
        expect(placeOf("/@alice/site/")).toEqual({ account: "alice", path: "/site" });
        expect(placeOf("/@alice/site/css")).toEqual({ account: "alice", path: "/site/css" });
        expect(placeOf("/@alice")).toEqual({ account: "alice", path: "/" });
        expect(placeOf("/@alice/")).toEqual({ account: "alice", path: "/" });
        expect(placeOf("/@bob/my%20photos/")).toEqual({ account: "bob", path: "/my photos" });
        expect(placeOf("/")).toBeNull();
        expect(placeOf("/index.html")).toBeNull();
    });
    it("writes a folder's address with a / at its end", () => {
        expect(folderAddress("alice", "/")).toBe("/@alice/");
        expect(folderAddress("alice", "/site/css")).toBe("/@alice/site/css/");
        expect(folderAddress("bob", "/my photos")).toBe("/@bob/my%20photos/");
    });
    it("copies a link by name and a link by content", () => {
        const origin = "https://ipfs.files.lvh.me:8741";
        expect(linkByName(origin, "alice", "/site/index.html", "file")).toBe(`${origin}/@alice/site/index.html`);
        expect(linkByName(origin, "alice", "/site/img", "folder")).toBe(`${origin}/@alice/site/img/`);
        expect(linkByContent(origin, entry("a", 1))).toBe(`${origin}/ipfs/bafyexample`);
    });
    // "#" begins a URL's fragment: a name with one is in an address only as %23, or a browser cuts the address there
    // and the server is asked for the folder above. Read back as a browser reads the address (`new URL`).
    it("writes a name that begins with # or has one in it as %23, so that the address is not cut at it", () => {
        const origin = "https://ipfs.files.lvh.me:8741";
        for (const name of ["#lahl5g6q6hxia", "a#b"]) {
            expect(nameFault(name)).toBeNull();
            expect(pathFault(`/to/${name}`)).toBeNull();
            expect(join("/to", name)).toBe(`/to/${name}`);
            expect(nameOf(`/to/${name}`)).toBe(name);
            expect(parentOf(`/to/${name}`)).toBe("/to");
            const escaped = name.replace("#", "%23");
            // A file's link by its name: nothing is after a "#", and the path's last name reads back as the name.
            const file = new URL(linkByName(origin, "alice", `/to/${name}`, "file"));
            expect(file.href).toBe(`${origin}/@alice/to/${escaped}`);
            expect([file.hash, file.pathname]).toEqual(["", `/@alice/to/${escaped}`]);
            expect(decodeURIComponent(file.pathname.split("/").pop()!)).toBe(name);
            // A folder of that name: its address in the page, and the page reading it again.
            const folder = new URL(linkByName(origin, "alice", `/to/${name}`, "folder"));
            expect([folder.hash, folder.pathname]).toEqual(["", folderAddress("alice", `/to/${name}`)]);
            expect(folderAddress("alice", `/to/${name}`)).toBe(`/@alice/to/${escaped}/`);
            expect(placeOf(folder.pathname)).toEqual({ account: "alice", path: `/to/${name}` });
        }
        // Written without the escape, the same address names the folder above: what the escape is for.
        expect(new URL(`${origin}/@alice/to/#lahl5g6q6hxia`).pathname).toBe("/@alice/to/");
    });
    // An account whose name does not fit its number ("tkbznonku") has "#lahl5g6q6hxia" as the number's text, which
    // is the account the plugin answers. THE FAULT THIS CATCHES: the account was written into an address as it is.
    it("writes an account whose text begins with # as %23 and reads it back (gofractally/psibase#2718)", () => {
        const origin = "https://ipfs.files.lvh.me:8741";
        const account = "#lahl5g6q6hxia";
        expect(folderAddress(account, "/")).toBe("/@%23lahl5g6q6hxia/");
        expect(folderAddress(account, "/docs")).toBe("/@%23lahl5g6q6hxia/docs/");
        for (const kind of ["file", "folder"]) {
            const link = new URL(linkByName(origin, account, "/docs/a b", kind));
            expect([link.hash, link.pathname]).toEqual(["", `/@%23lahl5g6q6hxia/docs/a%20b${kind === "folder" ? "/" : ""}`]);
            // As a browser reads it and the page then does: the same account.
            expect(placeOf(link.pathname)).toEqual({ account, path: "/docs/a b" });
        }
        expect(placeOf("/@%23lahl5g6q6hxia")).toEqual({ account, path: "/" });
        // A numbered account's "+" is escaped too, and read back.
        expect(folderAddress("alice+3", "/")).toBe("/@alice%2B3/");
        expect(placeOf("/@alice%2B3/")).toEqual({ account: "alice+3", path: "/" });
        expect(placeOf("/@alice+3/")).toEqual({ account: "alice+3", path: "/" });
        // An account that cannot be read is no place.
        expect(placeOf("/@%zz/")).toBeNull();
        // Written without the escape, a browser has no account at all: what the escape is for.
        expect(placeOf(new URL(`${origin}/@#lahl5g6q6hxia/docs/`).pathname)).toEqual({ account: "", path: "/" });
    });
    // The store's gateway and the terminal view write a name by the same rule (core, `in_address`): one file of vectors.
    it("writes every name of ../../../vectors/address-names.json as the file says, and reads it back", () => {
        expect(addressNames.names.length).toBeGreaterThanOrEqual(10);
        for (const [name, written] of addressNames.names) {
            expect(inAddress(name)).toBe(written);
            expect(folderAddress("alice", `/to/${name}`)).toBe(`/@alice/to/${written}/`);
            expect(placeOf(`/@alice/to/${written}/`)).toEqual({ account: "alice", path: `/to/${name}` });
        }
    });
    it("names the account's website", () => {
        expect(siteOf("alice", { protocol: "https:", host: "ipfs.files.lvh.me:8741" })).toEqual({
            name: "alice.files.lvh.me",
            url: "https://alice.files.lvh.me:8741/",
        });
    });
    it("joins and splits paths", () => {
        expect(join("/", "a")).toBe("/a");
        expect(join("/site", "css")).toBe("/site/css");
        expect(parentOf("/site/css")).toBe("/site");
        expect(parentOf("/site")).toBe("/");
        expect(nameOf("/site/index.html")).toBe("index.html");
        expect(within("/site/css", "/site")).toBe(true);
        expect(within("/site-next", "/site")).toBe(false);
    });
});

describe("sizes and kinds", () => {
    it("writes sizes as a person reads them", () => {
        expect(sizeOf(0)).toBe("0 bytes");
        expect(sizeOf(1)).toBe("1 byte");
        expect(sizeOf(4198)).toBe("4.1 KB");
        expect(sizeOf(217088)).toBe("212 KB");
        expect(sizeOf(40055603)).toBe("38.2 MB");
        expect(sizeOf(3 << 20)).toBe("3.0 MB");
    });
    it("reads the Type from what the plugin says of the name", () => {
        expect(kindOf(entry("index.html", 1, "text/html"))).toBe("web page");
        expect(kindOf(entry("app.js", 1, "text/javascript"))).toBe("script");
        expect(kindOf(entry("a.css", 1, "text/css"))).toBe("style sheet");
        expect(kindOf(entry("intro.mp4", 1, "video/mp4"))).toBe("video");
        expect(kindOf(entry("logo.png", 1, "image/png"))).toBe("image");
        expect(kindOf(entry("x.bin", 1, "application/octet-stream"))).toBe("file");
        expect(kindOf(entry("css", 0, "", "folder"))).toBe("folder");
    });
});

describe("names", () => {
    it("says why a name cannot be given", () => {
        expect(nameFault("a.txt")).toBeNull();
        expect(nameFault("")).toBe("Give it a name.");
        expect(nameFault("a/b")).toContain("/");
        expect(nameFault("..")).toContain("..");
        expect(nameFault("x".repeat(256))).toContain("255");
    });
    it("says so before sending when a folder would be too large, or a path too deep", () => {
        const many = Array.from({ length: 5000 }, (_, i) => `file-${i}.txt`);
        expect(roomFault([], ["a.txt"])).toBeNull();
        expect(roomFault(many.slice(0, 4000), ["one-more-with-a-long-name.txt"])).toBeNull();
        expect(roomFault(many, ["one-more-with-a-long-name.txt"])).toContain("too large");
        // The store's own vectors (vectors/folders.json): 5138 names of 7 bytes
        // naming 1 byte each and one of 58 are a node of exactly 262,144 bytes.
        const atTheBound = Array.from({ length: 5138 }, (_, i) => `f${String(i).padStart(6, "0")}`);
        expect(linkBytes(7)).toBe(51);
        expect(linkBytes(85)).toBe(129);
        expect(linkBytes(86)).toBe(131);
        expect(linkBytes(255)).toBe(301);
        expect(roomFault(atTheBound, ["z".repeat(58)])).toBeNull();
        expect(roomFault(atTheBound, ["z".repeat(59)])).toContain("too large");
        expect(pathFault("/a/b/c.txt")).toBeNull();
        expect(pathFault(`/${Array.from({ length: 17 }, () => "d").join("/")}`)).toContain("16 folders");
    });
    it("names a copy", () => {
        expect(copyName("index.html", ["index.html"])).toBe("index copy.html");
        expect(copyName("index.html", ["index.html", "index copy.html"])).toBe("index copy 2.html");
        expect(copyName("photos", [])).toBe("photos copy");
    });
});

describe("what the page says of a price and of a failure", () => {
    it("never shows the raw number of a price", () => {
        expect(priceOf({ bytes: 10, billed: true, amount: "124830", complete: true })).toBe("not available yet");
        expect(priceOf({ bytes: 10, billed: false, amount: "0", complete: true })).toBeNull();
    });
    it("says which of the banner's three states a website is in, from the two ids read apart", () => {
        expect(siteState("one", "")).toBe("none");
        expect(siteState("one", "one")).toBe("same");
        expect(siteState("two", "one")).toBe("differs");
        // Nothing read at site, and nothing shown: nothing is published.
        expect(siteState("", "")).toBe("none");
        // Something shown and nothing kept is not "the same".
        expect(siteState("", "one")).toBe("differs");
        // Only the owner is told what Publish does.
        expect(siteLine("none", "bob.example", false)).toBe("Nothing is published: bob.example shows no pages.");
        expect(siteLine("differs", "bob.example", false)).not.toContain("Publish");
        expect(siteLine("differs", "alice.example", true)).toContain("Publish shows these files there instead.");
        expect(siteLine("same", "alice.example", true)).toBe(siteLine("same", "alice.example", false));
    });
    it("reads another app's question out of a call that ended for it, and nothing out of any other failure", () => {
        const message = "needs-user: accounts Zq3_k-81AbCdEfGh: Allow ipfs to publish the pages of alice?";
        // On a page at the top of its own host the library names where to go (a hop); the id is never shown.
        const own = Object.assign(new Error(message), { name: "ClientPluginError", needs: { app: "accounts", hop: "hop-1" } });
        expect(askedOf(own)).toEqual({ sentence: "Allow ipfs to publish the pages of alice?", hop: "hop-1" });
        // In the dock: the same sentence, and no hop.
        expect(askedOf(new Error(message))).toEqual({ sentence: "Allow ipfs to publish the pages of alice?", hop: "" });
        expect(askedOf(new Error("declined: You did not allow ipfs to publish the pages of alice."))).toBeNull();
        expect(askedOf(new Error("there is already a folder of that name"))).toBeNull();
        expect(askedOf(null)).toBeNull();
    });
    it("says a person's no in the words of the app that asked", () => {
        expect(why(new Error("declined: You did not allow ipfs to publish the pages of alice."))).toBe(
            "You did not allow ipfs to publish the pages of alice.",
        );
    });
    it("says a failure in plain words", () => {
        expect(why(Object.assign(new Error("x"), { source: "host", code: "timeout" }))).toContain("did not answer in time");
        expect(why(new Error("alice has insufficient resource balance"))).toBe("Your account does not have enough fuel to pay for this.");
        expect(why(new Error("these are not the next chunks of the file's handle"))).toBe("These are not the next parts of the file's address.");
        expect(why(new Error("there is already a folder of that name"))).toBe("There is already a folder of that name.");
    });
});
