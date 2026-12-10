// End-to-end UI smoke test for the WebView2 window.
//
// 1. Runs the fake app installer (`test/fake-app.ps1`) unless --no-install.
// 2. Drives the real Tauri window over CDP:
//    search -> open uninstall dialog -> start -> wait for result ->
//    open quarantine view.
//
// Requires the app to run with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS pointing
// at --remote-debugging-port=9222, and the Vite dev server on port 1420.
import { execFileSync } from "node:child_process";
import { writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const port = process.env.CDP_PORT ?? "9222";
const shots = join(here, "shots");
mkdirSync(shots, { recursive: true });

if (!process.argv.includes("--no-install")) {
  execFileSync(
    "powershell",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "fake-app.ps1")],
    { stdio: "ignore" },
  );
}

const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page =
  targets.find((t) => t.type === "page" && t.url.includes("1420")) ??
  targets.find((t) => t.type === "page");
if (!page) throw new Error("No WebView2 page target found on port " + port);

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

async function evaluate(expression) {
  const response = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
  });
  if (response.result?.exceptionDetails) {
    throw new Error(JSON.stringify(response.result.exceptionDetails));
  }
  return response.result?.result?.value;
}

async function waitFor(label, expression, timeout = 60000) {
  const started = Date.now();
  while (Date.now() - started < timeout) {
    if (await evaluate(expression)) return true;
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  throw new Error(`Timed out waiting for ${label}`);
}

async function shot(name) {
  const response = await send("Page.captureScreenshot", { format: "png" });
  const file = join(shots, name);
  writeFileSync(file, Buffer.from(response.result.data, "base64"));
  console.log("  screenshot:", file);
}

const step = (text) => console.log(`\n> ${text}`);

step("Reload the window so the freshly installed app is in the inventory");
await send("Page.reload", { ignoreCache: true });
await waitFor("app shell", `document.querySelector('input[type="search"]') !== null`, 30000);

step("Search for the fake app");
await evaluate(`(() => {
  const input = document.querySelector('input[type="search"]');
  input.value = 'Silgi Test';
  input.dispatchEvent(new Event('input', { bubbles: true }));
  return true;
})()`);
await waitFor("search results", `document.querySelectorAll('.row.interactive').length === 1`);

step("Open the uninstall dialog");
await evaluate(`(() => {
  const row = document.querySelector('.row.interactive');
  const button = [...row.querySelectorAll('.row-actions button')].find((b) => b.innerText.includes('Kaldır'));
  button.click();
  return true;
})()`);
await waitFor("uninstall plan", `document.querySelector('.dialog .option-grid') !== null`, 90000);
const plan = await evaluate(`document.querySelector('.dialog .plan-grid')?.innerText ?? ''`);
console.log("  plan:", plan.replaceAll("\n", " | "));
await shot("01-plan.png");

step("Enable leftover quarantine, disable the restore point");
await evaluate(`(() => {
  const boxes = [...document.querySelectorAll('.dialog .option-grid input')];
  const set = (index, value) => { boxes[index].checked = value; boxes[index].dispatchEvent(new Event('change', { bubbles: true })); };
  set(0, false);
  set(2, true);
  return true;
})()`);

step("Start the uninstall");
await evaluate(`(() => {
  [...document.querySelectorAll('.dialog .dialog-foot button')].find((b) => b.innerText.includes('başlat')).click();
  return true;
})()`);
await waitFor("uninstall result", `document.querySelector('.dialog .result-line') !== null`, 120000);
await new Promise((resolve) => setTimeout(resolve, 800));
const result = await evaluate(`document.querySelector('.dialog')?.innerText ?? ''`);
console.log("  result:", result.replaceAll("\n", " | ").slice(0, 600));
await shot("02-result.png");

const banner = await evaluate(`document.querySelector('.dialog .banner.success')?.innerText ?? null`);
if (!banner) throw new Error("Quarantine confirmation banner is missing");
console.log("  banner:", banner);

step("Open the quarantine view");
await evaluate(`(() => {
  const button = [...document.querySelectorAll('.dialog .banner.success button')][0];
  button.click();
  return true;
})()`);
await waitFor(
  "quarantine view",
  `!document.querySelector('.dialog') &&
   (document.querySelector('.nav-item.active')?.innerText ?? '').trim().startsWith('Karantina') &&
   document.querySelectorAll('.content .card').length > 0`,
  30000,
);
await new Promise((resolve) => setTimeout(resolve, 700));
const quarantine = await evaluate(`document.querySelector('.content')?.innerText.slice(0, 500) ?? ''`);
console.log("  view:", quarantine.replaceAll("\n", " | "));
await shot("03-quarantine.png");

console.log("\nUI flow OK");
ws.close();
