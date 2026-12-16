// THE ONE PART OF THE FRONT PAGE THAT DEPENDS ON WHO IS SIGNED IN. The page is the same for everyone; a visitor has
// "Log in" and "Sign up" in the bar and the calls to make an account, and someone signed in has, in their place, the
// account's mark (its initial) and "Open Home". Which of the two shows is one word on the document's root, and the
// style sheet (index.html) does the rest: what is marked `data-when="out"` or `data-when="in"`.
//
// All this needs of the account is its NAME, as the node said it at `/common/whoami` (main.ts): the initial, and what
// the mark is called for someone who cannot see it. Nothing is signed and nothing is asked of a plugin.

/** `at`: this page's `location` (`https://www.<root>/`). Home's address on the same network. */
export const homeAddress = (at: Pick<Location, "protocol" | "host">): string =>
    `${at.protocol}//home.${at.host.slice(at.host.indexOf(".") + 1)}/`;

/**
 * `signedInAs`: the node's answer (the account's name; null for nobody; undefined when it could not be asked, which
 * is shown as nobody: a visitor's page offers nothing that is not also theirs).
 */
export const showAccount = (page: Document, at: Pick<Location, "protocol" | "host">, signedInAs: string | null | undefined): void => {
    const name = signedInAs || undefined;
    for (const a of page.querySelectorAll<HTMLAnchorElement>("[data-open-home]")) a.href = homeAddress(at);
    for (const mark of page.querySelectorAll<HTMLElement>("[data-avatar]")) {
        mark.textContent = name ? name[0] : "";
        if (name) mark.setAttribute("aria-label", `Signed in as ${name}`);
        else mark.removeAttribute("aria-label");
        mark.title = name ?? "";
    }
    page.documentElement.dataset.account = name ? "in" : "out";
};
