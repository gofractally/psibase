/// <reference types="vite/client" />

interface Window {
    /** The session question, asked by the inline script in index.html. */
    __whoami?: Promise<Response>;
}
