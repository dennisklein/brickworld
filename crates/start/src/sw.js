// The service worker of Brickgame (B-09): the game starts without a network.
//
// This is the only script in the repository, because a browser accepts a service worker
// only as a script file. `cargo xtask offline` replaces the three values below and
// writes the result to dist/sw.js, so the file changes with each release and the
// browser installs it again.
//
// - VERSION: a checksum of the release.
// - FILES: the addresses of the files that the browser must get. Except for the icons, an
//   address changes with the content of its file.
// - TEXTS: the content of the files that keep their address, such as the page and
//   pack.json. They come with this script, so the stored files are always of one release.
//
// With a network, the browser gets each file from the server. Thus a reload always
// gives the newest version, and the save module relies on this. The stored files are
// only for the time without a network. If the page itself was a stored one, all its
// other files are stored ones too, so it never gets files of two releases.

const VERSION = "{VERSION}";
const FILES = ["{FILES}"];
const TEXTS = ["{TEXTS}"];

// All pages of the same github.io address share the storage, so the name says whose it is.
const PREFIX = "brickgame-files-";
const NAME = PREFIX + VERSION;
const PAGE = new URL("./", self.location.href);
// The ids of the browser tabs that got the stored page.
const storedPages = new Set();

async function install() {
  const cache = await caches.open(NAME);
  // "no-cache": the browser asks the server if its own copy is current.
  await cache.addAll(FILES.map((file) => new Request(file, { cache: "no-cache" })));
  for (const [file, type, text] of TEXTS) {
    await cache.put(file, new Response(text, { headers: { "Content-Type": type } }));
  }
  await self.skipWaiting();
}

async function activate() {
  for (const name of await caches.keys()) {
    if (name.startsWith(PREFIX) && name !== NAME) await caches.delete(name);
  }
  await self.clients.claim();
}

async function answer({ request, clientId, resultingClientId }) {
  const url = new URL(request.url);
  const isPage =
    request.mode === "navigate" &&
    (url.pathname === PAGE.pathname || url.pathname === PAGE.pathname + "index.html");
  const cache = await caches.open(NAME);
  if (!isPage && storedPages.has(clientId)) {
    const stored = await cache.match(request);
    if (stored) return stored;
  }
  let response;
  try {
    // For the page, the browser must not use its own old copy.
    response = await (isPage ? fetch(request.url, { cache: "no-cache" }) : fetch(request));
    if (response.ok) return response;
  } catch {
    response = Response.error();
  }
  const stored = await cache.match(isPage ? PAGE : request);
  if (stored && isPage) storedPages.add(resultingClientId);
  return stored ?? response;
}

self.addEventListener("install", (event) => event.waitUntil(install()));
self.addEventListener("activate", (event) => event.waitUntil(activate()));
self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method === "GET" && new URL(request.url).origin === self.location.origin) {
    event.respondWith(answer(event));
  }
});
