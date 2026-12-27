// AN ADDRESS OF THE DOCK THAT AN APP'S PAGE HANDS OVER (a post's permalink in Forum is one): the app and the place it
// names (desk.ts `placeInDock`). The dock then shows that app there, and not its own page.
import { describe, expect, it } from "vitest";

import { placeInDock } from "./desk";

describe("the place an address of the dock names, handed over by an app's page", () => {
    it("AN APP'S PLACE: the app, and its path with what follows", () => {
        expect(placeInDock("/@forum/c/cats/t/12/3")).toEqual({ app: "forum", path: "/c/cats/t/12/3" });
        expect(placeInDock("/@forum/c/cats?sort=new#p3")).toEqual({ app: "forum", path: "/c/cats?sort=new#p3" });
        expect(placeInDock("/@forum/c/cats/join#s3cret")).toEqual({ app: "forum", path: "/c/cats/join#s3cret" });
        expect(placeInDock("/@tokens")).toEqual({ app: "tokens", path: "/" });
    });
    it("the dock's own page, and what is no app's place: nothing (the dock shows its own page, as it did)", () => {
        expect(placeInDock("/")).toBeUndefined();
        expect(placeInDock("/?welcome=alice")).toBeUndefined();
        expect(placeInDock("/settings")).toBeUndefined();
        expect(placeInDock("/@")).toBeUndefined();
        expect(placeInDock("/@Not_An_App/x")).toBeUndefined();
        expect(placeInDock(undefined)).toBeUndefined();
        expect(placeInDock(7)).toBeUndefined();
    });
    it("never another host's address, and never the dock inside its own address", () => {
        expect(placeInDock("//evil.example/@forum/x")).toBeUndefined();
        expect(placeInDock("https://evil.example/@forum/x")).toBeUndefined();
        expect(placeInDock("/@home/@forum/x")).toBeUndefined();
        expect(placeInDock("/@forum/\\\\evil.example")).toBeUndefined();
    });
});
