// WHAT EVERY READ OF THE PAGE TELLS REACT-QUERY ABOUT TIME: nothing of it runs on a clock
// (gofractally/psibase#2858; live.test.ts runs these options through react-query and fails on a timer).
//
// A read is made when the part of the page that shows it is drawn, when an event of the escrow says something
// changed, and at the person's moment while the page is not live (lib/live.ts). So:
//   - `refetchInterval: false`: not asked again because time passed;
//   - `retry: false`: a read that was refused is not tried again after a pause (react-query's own three tries);
//     the error is shown, with a press that reads again;
//   - `refetchOnWindowFocus`, `refetchOnReconnect` off: the page comes to the front by the dock's word, in one
//     place (lib/live.ts), not also by the document's;
//   - `gcTime: Infinity`: react-query sets a timer per answer to drop it five minutes after nothing shows it.
//     The page keeps what it read while the account's pages are drawn and drops all of it when they are not
//     (`useLive`'s end), by no clock.
export const READ = {
    retry: false,
    refetchInterval: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    gcTime: Infinity,
} as const;

/** A ticket's read: the same (the token service refuses a ticket's history while its index is built; that is shown, with the press). */
export const TICKET_READ = READ;
