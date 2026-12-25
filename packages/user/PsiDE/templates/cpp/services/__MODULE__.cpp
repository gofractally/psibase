// Round up without overflowing when the number of guests is large.
// C linkage keeps the export name stable for the React page.
extern "C" unsigned tables(unsigned guests, unsigned seats) {
    if (seats == 0)
        return 0;
    return guests / seats + (guests % seats != 0);
}
