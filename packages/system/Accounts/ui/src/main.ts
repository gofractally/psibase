// The Accounts page: see page.ts. Which hooks it has is the build's choice.
import { hooks } from "#hooks";

import { TABS, type Tab, mount } from "./page";

// The tab may be named in the address (`#program`): a link to one works.
const named = window.location.hash.slice(1) as Tab;
mount(document.getElementById("page")!, hooks, TABS.includes(named) ? named : "profile");
