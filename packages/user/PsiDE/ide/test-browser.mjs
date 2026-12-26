async function launch(engine, host) {
    let driver;
    try {
        driver = host.drivers()[engine];
    }
    catch {
        throw Error("Install playwright-core in the trusted PsiDE SDK or set PLAYWRIGHT_CORE to its absolute package directory.");
    }
    const env = {};
    for (const key of ["HOME", "PATH", "TMPDIR", "TMP", "TEMP", "LANG", "SystemRoot", "WINDIR", "LOCALAPPDATA", "USERPROFILE", "XDG_RUNTIME_DIR"])
        if (host.env[key])
            env[key] = host.env[key];
    const executablePath = host.env[engine === "webkit" ? "WEBKIT" : "CHROME"];
    if (executablePath && !/^(?:\/|[A-Za-z]:[\\/])/.test(executablePath))
        throw Error("Use an absolute path to a trusted browser executable.");
    const options = { headless: true, env, executablePath,
        ...(engine === "chromium" ? { chromiumSandbox: true } : {}) };
    try {
        return await driver.launch(options);
    }
    catch (error) {
        const message = String(error);
        if (!/Executable doesn't exist|executable doesn't exist/i.test(message) || executablePath)
            throw error;
        if (engine === "chromium") {
            try {
                return await driver.launch({ ...options, channel: "chrome" });
            }
            catch (second) {
                if (!/not found|doesn't exist/i.test(String(second)))
                    throw second;
            }
        }
        throw Error("Install the Playwright " + engine + " browser for this SDK or set " +
            (engine === "webkit" ? "WEBKIT" : "CHROME") + " to its executable. Tests never download a browser.");
    }
}
export async function withBrowser(host, engine, task) {
    const browser = await launch(engine, host);
    try {
        const server = await host.serve({ port: 0, quiet: true });
        try {
            return await task(browser, "http://127.0.0.1:" + server.address().port);
        }
        finally {
            server.close();
            server.closeAllConnections();
        }
    }
    finally {
        await browser.close();
    }
}
export async function isolatedPage(browser, origin, preview, task) {
    const context = await browser.newContext({ acceptDownloads: false, viewport: { width: 1450, height: 990 } });
    let timer;
    try {
        // In WebKit, touching navigator.serviceWorker in an opaque iframe throws.
        await context.addInitScript(() => {
            if (typeof ServiceWorkerContainer !== "undefined")
                ServiceWorkerContainer.prototype.register = async () => {
                    throw new DOMException("Service workers unavailable during tests", "SecurityError");
                };
        });
        await context.routeWebSocket("**/*", socket => socket.close());
        const entry = origin + "/__pside_test__";
        await context.route("**/*", route => {
            const request = route.request();
            const url = new URL(request.url());
            if (url.origin !== origin || request.method() !== "GET" ||
                /^\/(?:ai\/|workspace(?:\/|$)|target\.json|deploy(?:\/|$))/.test(url.pathname))
                return route.abort();
            if (!preview && url.href === entry)
                return route.fulfill({
                    contentType: "text/html", body: "<!doctype html><meta charset=utf-8><body></body>",
                });
            return route.continue();
        });
        const page = await context.newPage();
        page.setDefaultTimeout(30000);
        const guard = new Promise((_, reject) => {
            timer = setTimeout(() => reject(Error("Browser test deadline exceeded.")), 900000);
            page.on("pageerror", error => reject(error));
            page.on("dialog", dialog => {
                void dialog.dismiss().catch(() => { });
                reject(Error("Unexpected browser dialog in test run."));
            });
        });
        return await Promise.race([guard, (async () => {
                if (!preview)
                    await page.goto(entry);
                return task(page);
            })()]);
    }
    finally {
        clearTimeout(timer);
        await context.close();
    }
}
