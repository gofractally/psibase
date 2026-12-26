// A PAGE THE BROWSER KEPT AND SHOWS AGAIN IS LOADED ANEW, NOT REPAIRED (gofractally/psibase#3205).
//
// Safari keeps a page that is left for another and shows the same document again at Back (`pageshow` with
// `persisted`). While it was kept, the locks of its supervisor frame were freed (the host forgot the frame) and the
// page's library closed its channels: the document that comes back is on no host, and nothing in it would say so.
// What the dock showed is in its address and in what it keeps; a load from there is the page as anyone opens it.
export const loadAnewWhenKept = (page: Pick<Window, "addEventListener">, reload: () => void): void =>
    page.addEventListener("pageshow", (event) => {
        if ((event as PageTransitionEvent).persisted === true) reload();
    });
