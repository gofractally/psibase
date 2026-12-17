// The Accounts page: see page.ts. Which hooks it has is the build's choice.
import { hooks } from "#hooks";

import { TABS, type Tab, cleanName, mount } from "./page";

// The address may name the tab (`#program`), or an account and its tab (`#acme/authority`): a link to one works.
const named = () => {
    const parts = window.location.hash.slice(1).split("/");
    const tab = parts.pop() as Tab;
    return { account: cleanName(parts[0] ?? ""), tab: TABS.includes(tab) ? tab : ("profile" as Tab) };
};
const first = named();
const page = mount(document.getElementById("page")!, hooks, first.tab, first.account);
window.addEventListener("hashchange", () => {
    const next = named();
    page.show(next.account, next.tab);
});
