// MADE-UP DATA FOR ONE WALK (e2e/row-guard-mock.mjs). The walk puts this after data/mock.js in its own copy of the
// pages (their js/data.js). It adds two messages by other members to what the made-up layer answers for # random:
//
//   one whose TIME IS NO DATE: 2^64-1 milliseconds, in the form the plugin's answer carries it (text: the host
//   hands a 64-bit number beyond 2^53-1 as text) and as the data layer hands it on (site/js/data.js: `Number(...)`
//   of it);
//   one whose ROW CANNOT BE DRAWN: a field of a kind the page does not expect. No member can write that (the plugin
//   reads typed records): it stands for any reason one row's drawing throws.
//
// No part of the app, and no part of its preview.
(function () {
    "use strict";
    const data = window.TeamsData;
    const answered = data.lines.bind(data);
    const made = (id, author, at, text, more) => Object.assign({ id, author, at, text, edited: false, reactions: [], pictures: [], mentions: [], thread: null, also: false, parent: null, saved: false }, more);
    data.lines = async (...asked) => {
        const [team, conversation] = asked;
        const lines = await answered(...asked);
        if (team !== "t1" || conversation !== "random" || !lines.length) return lines;
        // (In the plugin's order, by time: the one whose time is past every date is last, whatever is sent after it.)
        return lines.concat(made("row-guard-undrawn", "james", lines[0].at + 60_000, "This row cannot be drawn.", { mentions: null }), made("row-guard-no-date", "vadim", Number("18446744073709551615"), "My clock is far ahead.")).sort((a, b) => a.at - b.at);
    };
})();
