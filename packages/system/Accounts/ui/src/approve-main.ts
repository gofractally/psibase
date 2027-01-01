// The approval page (approve.html): see approve.ts. Which hooks it has is the build's choice.
//
// THE HOOKS ARE THE FIRST IMPORT: with them the node's library is read, and as it is read in a frame it says
// this page's hello to Home, which draws a framed page only once that has come (hooks-live.ts says the rest).
//
// THIS PAGE STAYS AT ITS OWN ADDRESS. The Accounts page hands its tab to Home there (main.ts asks
// `hooks.home.leaving()`); this one is where an app at its own address sends the person to answer, and it asks
// no such thing.
import { hooks } from "#hooks";

import { mountApprove } from "./approve";

import { childApproval } from "./child-approval";

const page = document.getElementById("page")!;
const id = new URLSearchParams(window.location.search).get("request") ?? "";
if (/^child-[a-f0-9]{32}$/.test(id)) void childApproval(page, id);
else mountApprove(page, hooks, window.location.search);
