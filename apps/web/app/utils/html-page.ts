// Vault HTML pages (ADR-033). The frame's sandbox repeats the one in the response CSP, so
// forgetting either still leaves the other. Never add `allow-same-origin`: on the app origin,
// next to `allow-scripts`, it removes the sandbox.
export const PAGE_SANDBOX = 'allow-scripts allow-forms allow-downloads'

/** The server's cap (`pages::MAX_PAGE`): over it the answer is a 413, so no frame is shown. */
export const MAX_PAGE_BYTES = 25 * 1024 * 1024
