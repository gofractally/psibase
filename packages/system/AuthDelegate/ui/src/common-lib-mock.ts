// THE LIBRARY, FOR THE MOCK (vite.mock.config.mts): the mock is one file opened from disk, with no node and no
// Home, and the page's entries import one thing of the library before they start: `onlyInHome`. Here it answers
// what the library answers a page that is not the top of a tab on a network (a framed page; a page with no network
// above its host): false, the page goes on and starts. Nothing else of the library is in the mock: a page's entry
// that comes to import more fails the mock's build, which is where it is to be seen.
export const onlyInHome = (): boolean => false;
