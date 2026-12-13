import { describe, expect, it } from "vitest";

import { makeTeller, noticeOf, type Device, type Leave, type Notice } from "./notify";

const mail = (from: string, subject: string, thread = "aa") => ({ from, subject, thread });

const setup = (shown: boolean, leave: Leave) => {
    const said: string[] = [];
    const notices: Notice[] = [];
    const opened: string[] = [];
    let due: (() => void) | undefined;
    const device: Device = { shown: () => shown, leave: () => leave, show: (notice, open) => (notices.push(notice), open()) };
    const tell = makeTeller({ device, say: (words) => said.push(words), open: (thread) => opened.push(thread), later: (work) => (due = work) });
    return { said, notices, opened, tell, pass: () => due?.() };
};

describe("new mail, said to the person", () => {
    it("says one message by its sender and subject, and several as how many and from whom", () => {
        expect(noticeOf([])).toBeUndefined();
        expect(noticeOf([mail("bob", "Lunch")])).toEqual({ title: "New mail from bob", body: "Lunch", thread: "aa" });
        expect(noticeOf([mail("bob", "")])?.body).toBe("(no subject)");
        expect(noticeOf([mail("bob", "a"), mail("bob", "b"), mail("carol", "c")])).toEqual({ title: "3 new messages", body: "From bob and carol", thread: "" });
        expect(noticeOf([mail("a", ""), mail("b", ""), mail("c", ""), mail("d", "")])?.body).toBe("From a, b and 2 more");
    });

    it("says it in the page while the page is shown, and never by the device then", () => {
        const at = setup(true, "granted");
        at.tell(mail("bob", "Lunch"));
        expect(at.said).toEqual([]);
        at.pass();
        expect(at.said).toEqual(["New mail from bob: Lunch"]);
        expect(at.notices).toEqual([]);
    });

    it("what arrives together is one notice", () => {
        const at = setup(false, "granted");
        at.tell(mail("bob", "one", "01"));
        at.tell(mail("bob", "two", "02"));
        at.pass();
        expect(at.notices).toEqual([{ title: "2 new messages", body: "From bob", thread: "" }]);
        at.tell(mail("carol", "three", "03"));
        at.pass();
        expect(at.notices.length).toBe(2);
        expect(at.opened).toEqual(["", "03"]);
    });

    it("shows nothing of the device's where the person did not allow it, or the page is framed", () => {
        for (const leave of ["default", "denied", "no"] as const) {
            const at = setup(false, leave);
            at.tell(mail("bob", "Lunch"));
            at.pass();
            expect([at.said, at.notices]).toEqual([[], []]);
        }
    });
});
