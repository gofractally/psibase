// THE MOCK'S STAND-IN FOR THE NODE'S LIBRARY (vite.mock.config.mts names it for `@psibase/common-lib`). The mock is
// one file opened from disk, with sample data: there is no network above it and no Home, and of the library the page's
// entry asks one thing, whether to hand its tab to Home. The library's own answer there is no.
export const onlyInHome = (): boolean => false;
