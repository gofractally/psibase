import { expect, test } from "vitest";

import { kindOf, why } from "./plugin";

test("a failure of ChainMail's own kind is known by its kind, and the person reads only the sentence", () => {
    const full = new Error("plugin: files-full: ChainMail needs 4 MB more of your Files to keep “a.png”. Give it more space in Files, then try again.");
    expect(kindOf(full)).toBe("files-full");
    expect(why(full)).toBe("ChainMail needs 4 MB more of your Files to keep “a.png”. Give it more space in Files, then try again.");
    expect(kindOf(new Error("files-asked: Files is asking whether ChainMail may keep files for you."))).toBe("files-asked");
    expect(kindOf(new Error("files-declined: You did not let ChainMail keep files for you."))).toBe("files-declined");
    // Anything else has no kind, and Files' own words are never a kind.
    expect(kindOf(new Error("Transaction error: service 'ipfs' aborted with message: that would take the app's folder over the quota you gave it"))).toBe("");
    expect(kindOf(new Error("declined: you did not approve"))).toBe("");
});
