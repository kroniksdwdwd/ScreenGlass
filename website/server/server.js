#!/usr/bin/env node
/*
 * ScreenGlass website server.
 *
 * Serves the static site in website/ and adds the small dynamic parts:
 *   - GET  /api/config           which auth methods are enabled
 *   - GET  /api/me               current signed-in GitHub user
 *   - GET  /api/auth/github      start GitHub OAuth
 *   - GET  /api/auth/github/callback
 *   - POST /api/auth/dev         local preview sign-in (only when OAuth is off)
 *   - POST /api/auth/logout
 *   - GET  /api/messages         own messages, or every message for the owner
 *   - POST /api/messages         send a message to the owner
 *   - POST /api/messages/read    owner marks one or all messages as read
 *   - GET  /api/release          latest ScreenGlass release + Windows SHA-256
 *
 * Zero dependencies: only Node.js 18+ built-ins.
 */

"use strict";

const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");

const ROOT = path.resolve(__dirname, "..");
const PORT = Number(process.env.PORT || 4173);
const HOST = process.env.HOST || "127.0.0.1";
const OWNER_LOGIN = String(process.env.OWNER_LOGIN || "mreclick").toLowerCase();
const CLIENT_ID = process.env.GITHUB_CLIENT_ID || "";
const CLIENT_SECRET = process.env.GITHUB_CLIENT_SECRET || "";
const OAUTH = Boolean(CLIENT_ID && CLIENT_SECRET);
const ALLOW_DEV_LOGIN = process.env.ALLOW_DEV_LOGIN === "1";
const DEV_LOGIN = !OAUTH || ALLOW_DEV_LOGIN;
const PUBLIC_URL = (process.env.PUBLIC_URL || "").replace(/\/+$/, "");
const DATA_DIR = process.env.DATA_DIR || path.join(ROOT, "data");
const DATA_FILE = path.join(DATA_DIR, "messages.json");
const SESSION_TTL_MS = 14 * 24 * 60 * 60 * 1000;

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".svg": "image/svg+xml",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
  ".txt": "text/plain; charset=utf-8",
  ".md": "text/plain; charset=utf-8",
};

/* ------------------------------------------------------------- messages */

fs.mkdirSync(DATA_DIR, { recursive: true });

function loadMessages() {
  try {
    const parsed = JSON.parse(fs.readFileSync(DATA_FILE, "utf8"));
    return Array.isArray(parsed) ? parsed : [];
  } catch (_) {
    return [];
  }
}

let messages = loadMessages();

function saveMessages() {
  const tmp = `${DATA_FILE}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(messages, null, 2), "utf8");
  fs.renameSync(tmp, DATA_FILE);
}

/* Sessions live in memory; a restart signs everyone out. */
const sessions = new Map();
const rate = new Map(); // login -> [timestamps]

function newSession(user) {
  const token = crypto.randomBytes(32).toString("hex");
  sessions.set(token, { ...user, expires: Date.now() + SESSION_TTL_MS });
  return token;
}

function sessionUser(req) {
  const token = parseCookies(req).sg_session;
  if (!token) return null;
  const session = sessions.get(token);
  if (!session) return null;
  if (session.expires < Date.now()) {
    sessions.delete(token);
    return null;
  }
  return session;
}

/* -------------------------------------------------------------- helpers */

function parseCookies(req) {
  const out = {};
  const header = req.headers.cookie || "";
  header.split(";").forEach((part) => {
    const index = part.indexOf("=");
    if (index < 0) return;
    const key = part.slice(0, index).trim();
    const value = part.slice(index + 1).trim();
    try {
      out[key] = decodeURIComponent(value);
    } catch (_) {
      out[key] = value;
    }
  });
  return out;
}

function setCookie(res, name, value, options = {}) {
  const parts = [`${name}=${encodeURIComponent(value)}`, "Path=/", "HttpOnly", "SameSite=Lax"];
  if (options.maxAge !== undefined) parts.push(`Max-Age=${options.maxAge}`);
  if (options.secure) parts.push("Secure");
  const prev = res.getHeader("Set-Cookie");
  const list = Array.isArray(prev) ? prev.slice() : prev ? [String(prev)] : [];
  list.push(parts.join("; "));
  res.setHeader("Set-Cookie", list);
}

function isHttps(req) {
  if (req.headers["x-forwarded-proto"]) return String(req.headers["x-forwarded-proto"]).split(",")[0].trim() === "https";
  return Boolean(req.socket.encrypted) || PUBLIC_URL.startsWith("https://");
}

function sendJson(res, status, data) {
  const body = JSON.stringify(data);
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(body),
    "Cache-Control": "no-store",
  });
  res.end(body);
}

function redirect(res, location) {
  res.writeHead(302, { Location: location, "Cache-Control": "no-store" });
  res.end();
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let size = 0;
    req.on("data", (chunk) => {
      size += chunk.length;
      if (size > 24 * 1024) {
        reject(Object.assign(new Error("Request body too large"), { status: 413 }));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      if (!chunks.length) return resolve({});
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString("utf8")) || {});
      } catch (_) {
        reject(Object.assign(new Error("Invalid JSON body"), { status: 400 }));
      }
    });
    req.on("error", reject);
  });
}

function publicUser(user) {
  return user ? { login: user.login, avatar: user.avatar, role: user.role } : null;
}

function visibleMessages(user) {
  if (!user) return [];
  if (user.role === "owner") return messages;
  return messages.filter((msg) => msg.from.login.toLowerCase() === user.login.toLowerCase());
}

function cleanText(value, max) {
  return String(value == null ? "" : value)
    .replace(/\r\n/g, "\n")
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "")
    .trim()
    .slice(0, max);
}

/* ------------------------------------------------------------ GitHub API */

async function githubUserFromToken(token) {
  const res = await fetch("https://api.github.com/user", {
    headers: {
      Accept: "application/vnd.github+json",
      Authorization: `Bearer ${token}`,
      "User-Agent": "ScreenGlass-Website",
    },
    signal: AbortSignal.timeout(10000),
  });
  if (!res.ok) throw new Error(`GitHub user lookup failed (${res.status})`);
  const data = await res.json();
  if (!data || !data.login) throw new Error("GitHub returned no login");
  return {
    login: String(data.login),
    avatar: data.avatar_url || `https://github.com/${encodeURIComponent(data.login)}.png?size=96`,
    role: String(data.login).toLowerCase() === OWNER_LOGIN ? "owner" : "member",
  };
}

function callbackUrl(req) {
  if (PUBLIC_URL) return `${PUBLIC_URL}/api/auth/github/callback`;
  const proto = isHttps(req) ? "https" : "http";
  const host = req.headers["x-forwarded-host"] || req.headers.host || `127.0.0.1:${PORT}`;
  return `${proto}://${host}/api/auth/github/callback`;
}

/* ---------------------------------------------------------- release cache */

let releaseCache = { at: 0, data: null };

async function fetchRelease() {
  if (releaseCache.data && Date.now() - releaseCache.at < 10 * 60 * 1000) {
    return releaseCache.data;
  }
  const headers = {
    Accept: "application/vnd.github+json",
    "User-Agent": "ScreenGlass-Website",
  };
  const token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN;
  if (token) headers.Authorization = `Bearer ${token}`;

  const res = await fetch("https://api.github.com/repos/mreclick/ScreenGlass/releases/latest", {
    headers,
    signal: AbortSignal.timeout(8000),
  });
  if (!res.ok) throw new Error(`GitHub release lookup failed (${res.status})`);
  const rel = await res.json();
  const tag = rel.tag_name || "";
  const version = tag.replace(/^v/i, "");
  const assets = (rel.assets || []).map((asset) => ({
    name: asset.name,
    url: asset.browser_download_url,
    size: asset.size,
  }));

  let windowsHash = "";
  const sums = (rel.assets || []).find((asset) => asset.name === "SHA256SUMS.txt");
  if (sums && sums.browser_download_url) {
    try {
      const text = await (
        await fetch(sums.browser_download_url, { signal: AbortSignal.timeout(8000) })
      ).text();
      for (const line of text.split(/\r?\n/)) {
        const match = line.match(/^([0-9a-f]{64})\s+(.+Windows-x64-ScreenGlass-[0-9.]+-Setup\.exe)$/i);
        if (match) {
          windowsHash = match[1].toLowerCase();
          break;
        }
      }
    } catch (_) {
      /* hash stays empty; front-end falls back */
    }
  }

  const data = {
    tag,
    version,
    name: rel.name || tag,
    publishedAt: rel.published_at || null,
    htmlUrl: rel.html_url || "https://github.com/mreclick/ScreenGlass/releases/latest",
    windowsHash,
    assets,
  };
  releaseCache = { at: Date.now(), data };
  return data;
}

/* ---------------------------------------------------------------- routes */

async function handleApi(req, res, url) {
  const { pathname } = url;

  if (req.method === "GET" && pathname === "/api/config") {
    return sendJson(res, 200, { oauth: OAUTH, devLogin: DEV_LOGIN, owner: OWNER_LOGIN });
  }

  if (req.method === "GET" && pathname === "/api/me") {
    return sendJson(res, 200, { user: publicUser(sessionUser(req)), owner: OWNER_LOGIN });
  }

  if (req.method === "GET" && pathname === "/api/release") {
    try {
      const data = await fetchRelease();
      return sendJson(res, 200, data);
    } catch (error) {
      if (releaseCache.data) return sendJson(res, 200, releaseCache.data);
      return sendJson(res, 502, { error: error.message || "Release lookup failed" });
    }
  }

  if (req.method === "GET" && pathname === "/api/auth/github") {
    if (!OAUTH) {
      return redirect(res, "/?auth=error&reason=GitHub+OAuth+is+not+configured#contact");
    }
    const state = crypto.randomBytes(24).toString("hex");
    setCookie(res, "sg_state", state, { maxAge: 600, secure: isHttps(req) });
    const params = new URLSearchParams({
      client_id: CLIENT_ID,
      redirect_uri: callbackUrl(req),
      scope: "read:user",
      state,
      allow_signup: "true",
    });
    return redirect(res, `https://github.com/login/oauth/authorize?${params}`);
  }

  if (req.method === "GET" && pathname === "/api/auth/github/callback") {
    const fail = (reason) => redirect(res, `/?auth=error&reason=${encodeURIComponent(reason)}#contact`);
    try {
      if (!OAUTH) return fail("GitHub OAuth is not configured");
      const state = url.searchParams.get("state") || "";
      const expected = parseCookies(req).sg_state || "";
      setCookie(res, "sg_state", "", { maxAge: 0, secure: isHttps(req) });
      if (!state || !expected || state !== expected) return fail("Invalid OAuth state, try again");

      const code = url.searchParams.get("code");
      if (!code) return fail(url.searchParams.get("error_description") || "GitHub did not return a code");

      const tokenRes = await fetch("https://github.com/login/oauth/access_token", {
        method: "POST",
        headers: { Accept: "application/json", "Content-Type": "application/json" },
        body: JSON.stringify({
          client_id: CLIENT_ID,
          client_secret: CLIENT_SECRET,
          code,
          redirect_uri: callbackUrl(req),
        }),
        signal: AbortSignal.timeout(10000),
      });
      const tokenData = await tokenRes.json();
      if (!tokenRes.ok || !tokenData.access_token) {
        return fail(tokenData.error_description || tokenData.error || "Token exchange failed");
      }
      const user = await githubUserFromToken(tokenData.access_token);
      const token = newSession(user);
      setCookie(res, "sg_session", token, { maxAge: Math.floor(SESSION_TTL_MS / 1000), secure: isHttps(req) });
      return redirect(res, "/?auth=ok#contact");
    } catch (error) {
      return fail(error.message || "Sign-in failed");
    }
  }

  if (req.method === "POST" && pathname === "/api/auth/dev") {
    if (!DEV_LOGIN) return sendJson(res, 403, { error: "Dev sign-in is disabled" });
    const body = await readBody(req);
    const login = String(body.login || "").trim();
    if (!/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/.test(login)) {
      return sendJson(res, 400, { error: "Enter a valid GitHub username" });
    }
    const user = {
      login,
      avatar: `https://github.com/${encodeURIComponent(login)}.png?size=96`,
      role: login.toLowerCase() === OWNER_LOGIN ? "owner" : "member",
    };
    const token = newSession(user);
    setCookie(res, "sg_session", token, { maxAge: Math.floor(SESSION_TTL_MS / 1000), secure: false });
    return sendJson(res, 200, { user: publicUser(user) });
  }

  if (req.method === "POST" && pathname === "/api/auth/logout") {
    const token = parseCookies(req).sg_session;
    if (token) sessions.delete(token);
    setCookie(res, "sg_session", "", { maxAge: 0, secure: isHttps(req) });
    return sendJson(res, 200, { ok: true });
  }

  if (req.method === "GET" && pathname === "/api/messages") {
    const user = sessionUser(req);
    if (!user) return sendJson(res, 401, { error: "Sign in with GitHub first" });
    return sendJson(res, 200, { messages: visibleMessages(user), owner: OWNER_LOGIN });
  }

  if (req.method === "POST" && pathname === "/api/messages") {
    const user = sessionUser(req);
    if (!user) return sendJson(res, 401, { error: "Sign in with GitHub first" });
    const body = await readBody(req);
    const subject = cleanText(body.subject, 120) || "No subject";
    const text = cleanText(body.body, 4000);
    if (!text) return sendJson(res, 400, { error: "Write a message first" });

    const now = Date.now();
    const history = (rate.get(user.login) || []).filter((t) => now - t < 60 * 60 * 1000);
    if (history.length >= 30) {
      return sendJson(res, 429, { error: "You are sending messages too fast. Try again later." });
    }
    history.push(now);
    rate.set(user.login, history);

    const message = {
      id: crypto.randomUUID(),
      from: { login: user.login, avatar: user.avatar },
      subject,
      body: text,
      createdAt: new Date(now).toISOString(),
      read: false,
    };
    messages.push(message);
    saveMessages();
    return sendJson(res, 201, { message, messages: visibleMessages(user) });
  }

  if (req.method === "POST" && pathname === "/api/messages/read") {
    const user = sessionUser(req);
    if (!user) return sendJson(res, 401, { error: "Sign in first" });
    if (user.role !== "owner") return sendJson(res, 403, { error: "Only the owner can mark messages as read" });
    const body = await readBody(req);
    let changed = false;
    if (body.id) {
      const found = messages.find((msg) => msg.id === body.id);
      if (found && !found.read) {
        found.read = true;
        changed = true;
      }
    } else {
      messages.forEach((msg) => {
        if (!msg.read) {
          msg.read = true;
          changed = true;
        }
      });
    }
    if (changed) saveMessages();
    return sendJson(res, 200, { ok: true, messages: visibleMessages(user) });
  }

  return sendJson(res, 404, { error: "Not found" });
}

function serveStatic(req, res, url) {
  if (req.method !== "GET" && req.method !== "HEAD") {
    res.writeHead(405, { Allow: "GET, HEAD" });
    return res.end();
  }
  let rel = decodeURIComponent(url.pathname);
  if (rel === "/" || rel === "") rel = "/index.html";
  const filePath = path.resolve(ROOT, `.${rel}`);
  if (!filePath.startsWith(ROOT + path.sep) && filePath !== ROOT) {
    res.writeHead(403);
    return res.end("Forbidden");
  }
  // Never serve the server code or private data through the static handler.
  if (filePath.startsWith(path.join(ROOT, "server") + path.sep) || filePath.startsWith(DATA_DIR + path.sep)) {
    res.writeHead(404);
    return res.end("Not found");
  }
  fs.stat(filePath, (err, stat) => {
    if (err || !stat.isFile()) {
      res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
      return res.end("Not found");
    }
    const ext = path.extname(filePath).toLowerCase();
    const headers = {
      "Content-Type": MIME[ext] || "application/octet-stream",
      "Content-Length": stat.size,
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "strict-origin-when-cross-origin",
      "X-Frame-Options": "DENY",
    };
    if (ext === ".html") {
      headers["Cache-Control"] = "no-store";
      headers["Content-Security-Policy"] =
        "default-src 'self'; img-src 'self' data: https://github.com https://avatars.githubusercontent.com; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";
    } else if (ext === ".woff2" || ext === ".png" || ext === ".svg") {
      headers["Cache-Control"] = "public, max-age=86400";
    } else if (ext === ".css" || ext === ".js") {
      headers["Cache-Control"] = "no-store";
    } else {
      headers["Cache-Control"] = "no-store";
    }
    res.writeHead(200, headers);
    if (req.method === "HEAD") return res.end();
    fs.createReadStream(filePath).pipe(res);
  });
}

const server = http.createServer(async (req, res) => {
  try {
    const host = req.headers.host || `127.0.0.1:${PORT}`;
    const url = new URL(req.url || "/", `http://${host}`);
    if (url.pathname.startsWith("/api/")) {
      await handleApi(req, res, url);
    } else {
      serveStatic(req, res, url);
    }
  } catch (error) {
    if (res.headersSent) return res.end();
    const status = error.status || 500;
    if (url_is_api(req)) return sendJson(res, status, { error: error.message || "Server error" });
    res.writeHead(status, { "Content-Type": "text/plain; charset=utf-8" });
    res.end(error.message || "Server error");
  }
});

function url_is_api(req) {
  return String(req.url || "").startsWith("/api/");
}

server.listen(PORT, HOST, () => {
  console.log(`ScreenGlass website: http://${HOST === "0.0.0.0" ? "localhost" : HOST}:${PORT}`);
  console.log(`  owner:      @${OWNER_LOGIN}`);
  console.log(`  GitHub OAuth: ${OAUTH ? "configured" : "not configured (set GITHUB_CLIENT_ID / GITHUB_CLIENT_SECRET)"}`);
  console.log(`  dev sign-in:  ${DEV_LOGIN ? "enabled (preview only)" : "disabled"}`);
  console.log(`  data file:    ${DATA_FILE}`);
});
