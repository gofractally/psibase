/// <reference types="vite/client" />

interface Window {
    /**
     * The session question, asked by the inline script in index.html. The
     * account module takes the answer up (common-lib, account.ts).
     */
    __whoami?: Promise<Response>;
}
