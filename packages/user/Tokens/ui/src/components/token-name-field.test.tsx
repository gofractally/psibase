import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { TokenNameField } from "./token-name-field";

// The name an issuer types for a new token: small letters as stored, at
// most 18 characters, and NO RULE OF THE PAGE'S OWN said as a refusal
// (the plugin refuses a text that is no name, in its own words).
describe("the name field of a new token", () => {
    const markup = (value: string) =>
        renderToStaticMarkup(
            <TokenNameField user="alice" value={value} onChange={() => {}} />,
        );
    const input = (value: string) => /<input[^>]*>/.exec(markup(value))![0];

    it("takes a name in small letters, of at most 18 characters, and puts none in capitals", () => {
        const field = input("");
        expect(field).toContain('placeholder="gold"');
        expect(field).toContain('maxLength="18"');
        expect(field).toContain('autoCapitalize="none"');
        expect(field).not.toMatch(/uppercase/);
        // What was typed is shown as it is.
        expect(input("usd-savings")).toContain('value="usd-savings"');
    });

    it("says only that the name is for good: what is no name is the plugin's to say", () => {
        for (const typed of ["", "gold", "not a name", "q9q9q9q9q9q9q9q9q9"]) {
            const hint = /data-testid="create-name-hint"[^>]*>([^<]*)</.exec(
                markup(typed),
            )![1];
            expect(hint, typed).toBe("This cannot be changed later.");
        }
    });
});
