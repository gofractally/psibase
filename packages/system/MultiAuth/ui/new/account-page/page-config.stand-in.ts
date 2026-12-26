// In the place of `/page-config.js`: auth-multi's own, AS IT IS SERVED (../site/page-config.js), so that what a test
// holds of the page is held of that file.
export const { config } = (await import("../../site/page-config.js" as string)) as { config: { tabs: string[]; shared: boolean; list?: string } };
