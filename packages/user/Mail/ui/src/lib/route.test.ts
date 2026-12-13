import { describe, expect, it } from "vitest";

import { fullTime, listTime, sizeOf, span } from "@/lib/format";
import { type Route, parse, write } from "@/lib/route";

const back = (route: Route) => {
    const [path, search = ""] = write(route).split("?");
    return parse(path, search ? `?${search}` : "");
};

describe("the page's addresses", () => {
    it("every place has an address that leads back to it", () => {
        const places: Route[] = [
            { at: "list", folder: "inbox", query: "" },
            { at: "list", folder: "label:Work & play/2", query: "from:alice has:attachment" },
            { at: "thread", thread: "0123456789abcdef0123456789abcdef", folder: "starred", query: "x y" },
            { at: "compose", draft: "0123456789abcdef0123456789abcdef", reply: "", how: "reply", folder: "inbox", to: "" },
            { at: "compose", draft: "", reply: "0123456789abcdef0123456789abcdef", how: "all", folder: "sent", to: "" },
            { at: "settings" },
        ];
        for (const place of places) expect(back(place)).toEqual(place);
        expect(write({ at: "list", folder: "inbox", query: "" })).toBe("/");
    });

    it("an address that is none is the inbox", () => {
        expect(parse("/t/not-a-thread", "")).toEqual({ at: "list", folder: "inbox", query: "" });
        expect(parse("/whatever/else", "?q=a")).toEqual({ at: "list", folder: "inbox", query: "a" });
    });
});

describe("the page's words", () => {
    it("for a span, a size and a time", () => {
        expect([3600, 86400, 7 * 86400, 30 * 86400, 365 * 86400].map(span)).toEqual(["1 hour", "1 day", "7 days", "30 days", "1 year"]);
        expect([812, 14 * 1024, 1.2 * 1024 * 1024].map(sizeOf)).toEqual(["812 B", "14 KB", "1.2 MB"]);
        const now = new Date(2026, 11, 12, 15, 0).getTime();
        expect(listTime(new Date(2026, 11, 12, 9, 5).getTime(), now)).toBe("09:05");
        expect(listTime(new Date(2026, 10, 3, 9, 5).getTime(), now)).toBe("3 Nov");
        expect(listTime(new Date(2025, 10, 3, 9, 5).getTime(), now)).toBe("3 Nov 2025");
        expect(fullTime(new Date(2026, 11, 12, 9, 5).getTime())).toBe("Sat, 12 Dec 2026, 09:05");
    });
});
