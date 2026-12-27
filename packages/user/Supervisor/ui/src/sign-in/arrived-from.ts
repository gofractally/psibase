// THE PAGE A VISITOR WAS ON when a call there needed the account's signature and the tab was sent to the sign-in page
// (`refresh=1`; main.ts `start`, key-again.ts `keyRound`): the app and the path, as the address gives them.
//
// AN ADDRESS THAT NAMES NO APP IS THE DOCK'S ADDRESS, exactly as `app=home&path=/` is (destination.ts
// `readDestination`): the page the visitor was on is then the destination's, and nothing else the link wrote goes
// with it. A name the address does give is kept as it is given, this host's own among them: main.ts decides what
// each is.
//
// (Nothing is imported here.)

/** The app and path the visitor was on; `destination`: what the page reads its address as (`readDestination`). */
export const arrivedFrom = (query: URLSearchParams, destination: { app: string; path: string }): { app: string; path: string } => {
    const app = query.get("app");
    return app ? { app, path: query.get("path") ?? "/" } : { app: destination.app, path: destination.path };
};
