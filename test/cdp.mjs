// Minimal Chrome DevTools Protocol driver for the WebView2 window.
// Usage:
//   node test/cdp.mjs "<js expression>" [screenshot.png]
// Requires the app to run with:
//   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222
import { readFileSync, writeFileSync } from "node:fs";

const args = process.argv.slice(2);
const expression =
  args[0] === "--file" ? readFileSync(args[1], "utf8") : args[0];
const shot = args[0] === "--file" ? args[2] : args[1];
const port = process.env.CDP_PORT ?? "9222";

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page =
  targets.find((t) => t.type === "page" && t.url.includes("1420")) ??
  targets.find((t) => t.type === "page");
if (!page) {
  console.error("No page target found:", JSON.stringify(targets.map((t) => [t.type, t.url])));
  process.exit(1);
}

const ws = new WebSocket(page.webSocketDebuggerUrl);
let nextId = 0;
const pending = new Map();
ws.addEventListener("message", (event) => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
  }
});
await new Promise((resolve) => ws.addEventListener("open", resolve, { once: true }));

function send(method, params = {}) {
  const id = ++nextId;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve) => pending.set(id, resolve));
}

if (expression) {
  const response = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  const result = response.result;
  if (result?.exceptionDetails) {
    console.error(JSON.stringify(result.exceptionDetails, null, 2));
    process.exitCode = 1;
  } else {
    const value = result?.result?.value;
    console.log(typeof value === "string" ? value : JSON.stringify(value ?? result?.result?.description, null, 2));
  }
}

if (shot) {
  const response = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(shot, Buffer.from(response.result.data, "base64"));
  console.log(`screenshot: ${shot}`);
}

ws.close();
