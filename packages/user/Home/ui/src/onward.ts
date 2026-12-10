// WHERE AN ADDRESS OF `home.<network>` GOES ON TO: the dock, a page of the
// supervisor's own host, with the app and its route in the address's
// fragment (packages/user/Supervisor/ui/src/dock/desk.ts `dockAddress`).
//
//   home.<network>/                      ->  supervisor.<network>/dock/
//   home.<network>/@tokens/send?to=bob#m ->  supervisor.<network>/dock/#/@tokens/send?to=bob#m
//
// Anything that is not one of the old dock's addresses goes to the dock's
// first page. Nothing of the address is trusted for more than that: the
// dock itself decides what it shows (only the apps of its list).

const OLD = /^\/@[a-z][a-z0-9-]{0,17}(\/.*)?$/;

export const onward = (at: { protocol: string; host: string; pathname: string; search: string; hash: string }): string => {
    const root = at.host.slice(at.host.indexOf(".") + 1);
    const dock = `${at.protocol}//supervisor.${root}/dock/`;
    return OLD.test(at.pathname) ? `${dock}#${at.pathname}${at.search}${at.hash}` : dock;
};
