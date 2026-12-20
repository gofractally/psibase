// THE ASK PAGE'S FIRST SCRIPT (ask.html loads this, and this loads ask.js).
//
// The ask page is the body of Home's one window when a send unwinds through a shared account: Home frames it and hands it the
// question. AT THE TOP OF A TAB there is no question to put, and a question's body has no place of its own in the
// app: the placeholder is taken away, nothing else is drawn, ask.js (the plugin, the reads) is not loaded, and the
// tab goes to Home with the shared account's app open at its front page. (On a host with no network above it there is no Home: the
// page stays empty.)
import { appAddressInDock, dockOrigin } from "/common/common-lib.js";

if (window.parent !== window) void import("/ask.js");
else {
    document.getElementById("page").replaceChildren();
    if (dockOrigin(location)) location.replace(appAddressInDock("/", "", location));
}
