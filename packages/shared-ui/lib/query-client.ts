import { QueryClient } from "@tanstack/react-query";

import { isSessionExpiredError } from "@shared/lib/session-expired";

export const queryClient = new QueryClient({
    defaultOptions: {
        queries: {
            retry: (failureCount, error) =>
                !isSessionExpiredError(error) && failureCount < 3,
        },
    },
});
