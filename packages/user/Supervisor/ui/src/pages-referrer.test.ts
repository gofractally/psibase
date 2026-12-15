// @vitest-environment node
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

// A document of the supervisor is opened inside the page the node serves to enter an app, and that page says
// `no-referrer`. A document that states no policy of its own takes its parent's in WebKit, and what it then posts
// to an app's host says no origin: the node takes those posts from this origin alone and refuses them. So each
// page that posts or sends the visitor to an app's host states its own policy: the origin and nothing more of
// the address (a path or a query of a sign-in page never leaves in a Referer).
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const POLICY = '<meta name="referrer" content="strict-origin-when-cross-origin" />';
// Pages that post to no app's host and send nobody on; each says why it is not in the rule.
const APART: Record<string, string> = {
    "outside.html": "asks hosts outside the network, which are told nothing: no-referrer",
    "cli-login.html": "its address carries the terminal's one-time code: no-referrer",
    "password-field-test.html": "a test page, not shipped to a visitor's flow",
    "name-field-test.html": "a test page with no script and no request of its own, not shipped to a visitor's flow",
};

describe("the supervisor's pages state their own referrer policy", () => {
    const pages = readdirSync(root).filter((name) => name.endsWith(".html"));
    it("every page is either in the rule or named apart", () => {
        expect(pages.length).toBeGreaterThan(Object.keys(APART).length);
        for (const name of Object.keys(APART)) expect(pages).toContain(name);
    });
    for (const name of pages.filter((p) => !(p in APART)))
        it(`${name} sends its origin, and only its origin, to another host`, () => {
            const html = readFileSync(join(root, name), "utf8");
            const said = html.match(/<meta\s+name="referrer"[^>]*>/g) ?? [];
            expect(said).toEqual([POLICY]);
            // Before any script: a policy stated after a script has started is not the one its requests go by.
            expect(html.indexOf(POLICY)).toBeLessThan(html.indexOf("<script"));
        });
    for (const name of ["outside.html", "cli-login.html"])
        it(`${name} says nothing of itself to another host`, () => {
            const html = readFileSync(join(root, name), "utf8");
            expect(html.match(/<meta\s+name="referrer"[^>]*>/g)).toEqual(['<meta name="referrer" content="no-referrer" />']);
            // Before the page's own script, which is what makes its requests.
            expect(html.indexOf('name="referrer"')).toBeLessThan(html.indexOf('<script type="module"'));
        });
    it("the arrival's post to the app's host says the policy with the request too", () => {
        const source = readFileSync(join(root, "src", "arrive.ts"), "utf8");
        const post = source.slice(source.indexOf("/common/accept-session`"));
        expect(post.slice(0, post.indexOf("})"))).toContain('referrerPolicy: "strict-origin-when-cross-origin"');
    });
});
