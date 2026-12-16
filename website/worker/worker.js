/*
 * ScreenGlass website API on Cloudflare Workers + D1.
 *
 * Same endpoints as website/server/server.js, but designed for the static
 * GitHub Pages frontend:
 *   - cross-origin JSON API with Bearer session tokens (no third-party cookies)
 *   - GitHub OAuth state stored in D1 and verified back on the frontend
 *   - messages, sessions and OAuth states persisted in D1
 *   - /api/release proxies the latest GitHub release + Windows SHA-256
 *
 * Secrets (wrangler secret put / dashboard):
 *   GITHUB_CLIENT_ID, GITHUB_CLIENT_SECRET
 * Optional vars:
 *   OWNER_LOGIN      (default: mreclick)
 *   PUBLIC_SITE_URL  (default: https://mreclick.github.io/ScreenGlass/)
 *   ALLOWED_ORIGINS  (default: https://mreclick.github.io)
 */

const SESSION_TTL_MS = 14 * 24 * 60 * 60 * 1000;
const OAUTH_STATE_TTL_MS = 10 * 60 * 1000;
const RELEASE_TTL_MS = 10 * 60 * 1000;
const MAX_BODY = 24 * 1024;
const DEFAULT_SITE_URL = "https://mreclick.github.io/ScreenGlass/";
const DEFAULT_ALLOWED_ORIGINS = "https://mreclick.github.io";
const OWNER_LOGIN = "mreclick";

const encoder = new TextEncoder();

/* ------------------------------------------------------------- utilities */

function ownerLogin(env) {
  return String(env.OWNER_LOGIN || OWNER_LOGIN).trim().toLowerCase();
}

function siteUrl(env) {
  return String(env.PUBLIC_SITE_URL || DEFAULT_SITE_URL).replace(/\/+$/, "");
}

function allowedOrigins(env) {
  return String(env.ALLOWED_ORIGINS || DEFAULT_ALLOWED_ORIGINS)
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

function corsHeaders(request, env) {
  const origin = request.headers.get("Origin") || "";
  const allowed = allowedOrigins(env);
  const allowOrigin = origin && (allowed.includes("*") || allowed.includes(origin));
  return {
    ...(allowOrigin ? { "Access-Control-Allow-Origin": origin, Vary: "Origin" } : {}),
    "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type, Authorization, Accept",
    "Access-Control-Max-Age": "86400",
  };
}

function json(request, env, status, data) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
      ...corsHeaders(request, env),
    },
  });
}

function redirect(request, env, location) {
  return new Response(null, {
    status: 302,
    headers: {
      Location: location,
      "Cache-Control": "no-store",
      ...corsHeaders(request, env),
    },
  });
}

function httpError(status, message) {
  const error = new Error(message);
  error.status = status;
  return error;
}

function randomHex(bytes = 32) {
  const data = crypto.getRandomValues(new Uint8Array(bytes));
  return Array.from(data, (value) => value.toString(16).padStart(2, "0")).join("");
}

async function sha256Hex(value) {
  const digest = await crypto.subtle.digest("SHA-256", encoder.encode(String(value)));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function cleanText(value, max) {
  return String(value == null ? "" : value)
    .replace(/\r\n/g, "\n")
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "")
    .trim()
    .slice(0, max);
}

async function readJson(request) {
  const declared = Number(request.headers.get("Content-Length") || 0);
  if (declared > MAX_BODY) throw httpError(413, "Request body too large");
  const text = await request.text();
  if (new TextEncoder().encode(text).length > MAX_BODY) {
    throw httpError(413, "Request body too large");
  }
  if (!text.trim()) return {};
  let data;
  try {
    data = JSON.parse(text);
  } catch (_) {
    throw httpError(400, "Invalid JSON body");
  }
  if (!data || typeof data !== "object" || Array.isArray(data)) {
    throw httpError(400, "Invalid JSON body");
  }
  return data;
}

/* --------------------------------------------------------------- sessions */

function bearerToken(request) {
  const header = request.headers.get("Authorization") || "";
  const match = header.match(/^Bearer\s+(\S+)$/i);
  return match ? match[1] : "";
}

async function sessionUser(request, env) {
  const token = bearerToken(request);
  if (!token) return null;
  const hash = await sha256Hex(token);
  const row = await env.DB.prepare(
    "SELECT login, avatar, role, expires_at FROM sessions WHERE token_hash = ?"
  )
    .bind(hash)
    .first();
  if (!row) return null;
  if (Number(row.expires_at) < Date.now()) {
    await env.DB.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(hash).run();
    return null;
  }
  return { login: row.login, avatar: row.avatar, role: row.role };
}

async function createSession(env, user) {
  const token = randomHex(32);
  const hash = await sha256Hex(token);
  const expires = Date.now() + SESSION_TTL_MS;
  await env.DB.prepare(
    "INSERT INTO sessions (token_hash, login, avatar, role, expires_at) VALUES (?, ?, ?, ?, ?)"
  )
    .bind(hash, user.login, user.avatar || "", user.role, expires)
    .run();
  // Best-effort cleanup of expired sessions and states.
  const now = Date.now();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM sessions WHERE expires_at < ?").bind(now),
    env.DB.prepare("DELETE FROM oauth_states WHERE expires_at < ?").bind(now),
  ]);
  return token;
}

function publicUser(user) {
  return user ? { login: user.login, avatar: user.avatar, role: user.role } : null;
}

/* --------------------------------------------------------------- messages */

function rowToMessage(row) {
  return {
    id: row.id,
    from: { login: row.login, avatar: row.avatar || "" },
    subject: row.subject,
    body: row.body,
    createdAt: row.created_at,
    read: Boolean(row.read),
  };
}

async function visibleMessages(env, user) {
  if (!user) return [];
  let result;
  if (user.role === "owner") {
    result = await env.DB.prepare("SELECT * FROM messages ORDER BY seq ASC").all();
  } else {
    result = await env.DB.prepare(
      "SELECT * FROM messages WHERE lower(login) = lower(?) ORDER BY seq ASC"
    )
      .bind(user.login)
      .all();
  }
  return (result.results || []).map(rowToMessage);
}

/* -------------------------------------------------------------- GitHub API */

async function githubUserFromToken(token, env) {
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
  const login = String(data.login);
  return {
    login,
    avatar: data.avatar_url || `https://github.com/${encodeURIComponent(login)}.png?size=96`,
    role: login.toLowerCase() === ownerLogin(env) ? "owner" : "member",
  };
}

function safeReturnTo(value, env) {
  const fallback = `${siteUrl(env)}/`;
  if (!value) return fallback;
  try {
    const candidate = new URL(value);
    const allowed = new URL(siteUrl(env));
    const normalize = (pathname) => pathname.replace(/\/+$/, "") || "/";
    if (
      candidate.protocol === "https:" &&
      candidate.origin === allowed.origin &&
      normalize(candidate.pathname) === normalize(allowed.pathname)
    ) {
      return `${candidate.origin}${candidate.pathname}`;
    }
  } catch (_) {
    /* ignore */
  }
  return fallback;
}

function callbackUrl(request) {
  return `${new URL(request.url).origin}/api/auth/github/callback`;
}

function authRedirect(request, env, base, params, hash = "contact") {
  const url = new URL(safeReturnTo(base, env));
  for (const [key, value] of Object.entries(params)) url.searchParams.set(key, value);
  url.hash = hash;
  return redirect(request, env, url.toString());
}

/* ---------------------------------------------------------- release cache */

let releaseCache = { at: 0, data: null };

async function fetchRelease(env) {
  if (releaseCache.data && Date.now() - releaseCache.at < RELEASE_TTL_MS) {
    return releaseCache.data;
  }
  const headers = {
    Accept: "application/vnd.github+json",
    "User-Agent": "ScreenGlass-Website",
  };
  if (env.GH_TOKEN) headers.Authorization = `Bearer ${env.GH_TOKEN}`;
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
        const match = line.match(
          /^([0-9a-f]{64})\s+(.+Windows-x64-ScreenGlass-[0-9.]+-Setup\.exe)$/i
        );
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

async function handleApi(request, env, url) {
  const { pathname } = url;
  const method = request.method;

  if (method === "GET" && pathname === "/api/config") {
    const oauth = Boolean(env.GITHUB_CLIENT_ID && env.GITHUB_CLIENT_SECRET);
    return json(request, env, 200, { oauth, devLogin: false, owner: ownerLogin(env) });
  }

  if (method === "GET" && pathname === "/api/me") {
    const user = await sessionUser(request, env);
    return json(request, env, 200, { user: publicUser(user), owner: ownerLogin(env) });
  }

  if (method === "GET" && pathname === "/api/release") {
    try {
      return json(request, env, 200, await fetchRelease(env));
    } catch (error) {
      if (releaseCache.data) return json(request, env, 200, releaseCache.data);
      return json(request, env, 502, { error: error.message || "Release lookup failed" });
    }
  }

  if (method === "GET" && pathname === "/api/auth/github") {
    if (!env.GITHUB_CLIENT_ID || !env.GITHUB_CLIENT_SECRET) {
      return authRedirect(request, env, "", { auth: "error", reason: "GitHub OAuth is not configured" });
    }
    const clientState = String(url.searchParams.get("state") || "").slice(0, 200);
    const returnTo = safeReturnTo(url.searchParams.get("return_to"), env);
    const state = randomHex(24);
    const now = Date.now();
    await env.DB.prepare(
      "INSERT INTO oauth_states (state_hash, client_state, return_to, expires_at) VALUES (?, ?, ?, ?)"
    )
      .bind(await sha256Hex(state), clientState, returnTo, now + OAUTH_STATE_TTL_MS)
      .run();
    const params = new URLSearchParams({
      client_id: env.GITHUB_CLIENT_ID,
      redirect_uri: callbackUrl(request),
      scope: "read:user",
      state,
      allow_signup: "true",
    });
    return redirect(request, env, `https://github.com/login/oauth/authorize?${params}`);
  }

  if (method === "GET" && pathname === "/api/auth/github/callback") {
    const state = url.searchParams.get("state") || "";
    const code = url.searchParams.get("code") || "";
    let clientState = "";
    let returnTo = "";
    try {
      if (!state) return authRedirect(request, env, "", { auth: "error", reason: "Missing OAuth state" });
      const hash = await sha256Hex(state);
      const row = await env.DB.prepare(
        "SELECT client_state, return_to, expires_at FROM oauth_states WHERE state_hash = ?"
      )
        .bind(hash)
        .first();
      if (row) {
        clientState = row.client_state || "";
        returnTo = row.return_to || "";
        await env.DB.prepare("DELETE FROM oauth_states WHERE state_hash = ?").bind(hash).run();
      }
      if (!row || Number(row.expires_at) < Date.now()) {
        return authRedirect(request, env, returnTo, { auth: "error", reason: "OAuth session expired, try again", state: clientState });
      }
      if (!env.GITHUB_CLIENT_ID || !env.GITHUB_CLIENT_SECRET) {
        return authRedirect(request, env, returnTo, { auth: "error", reason: "GitHub OAuth is not configured", state: clientState });
      }
      if (!code) {
        const reason = url.searchParams.get("error_description") || "GitHub did not return a code";
        return authRedirect(request, env, returnTo, { auth: "error", reason, state: clientState });
      }
      const tokenRes = await fetch("https://github.com/login/oauth/access_token", {
        method: "POST",
        headers: { Accept: "application/json", "Content-Type": "application/json" },
        body: JSON.stringify({
          client_id: env.GITHUB_CLIENT_ID,
          client_secret: env.GITHUB_CLIENT_SECRET,
          code,
          redirect_uri: callbackUrl(request),
        }),
        signal: AbortSignal.timeout(10000),
      });
      const tokenData = await tokenRes.json();
      if (!tokenRes.ok || !tokenData.access_token) {
        const reason = tokenData.error_description || tokenData.error || "Token exchange failed";
        return authRedirect(request, env, returnTo, { auth: "error", reason, state: clientState });
      }
      const user = await githubUserFromToken(tokenData.access_token, env);
      const token = await createSession(env, user);
      return authRedirect(request, env, returnTo, { auth: "ok", token, state: clientState });
    } catch (error) {
      return authRedirect(request, env, returnTo, {
        auth: "error",
        reason: error.message || "Sign-in failed",
        state: clientState,
      });
    }
  }

  if (method === "POST" && pathname === "/api/auth/dev") {
    return json(request, env, 403, { error: "Dev sign-in is disabled" });
  }

  if (method === "POST" && pathname === "/api/auth/logout") {
    const token = bearerToken(request);
    if (token) {
      await env.DB.prepare("DELETE FROM sessions WHERE token_hash = ?")
        .bind(await sha256Hex(token))
        .run();
    }
    return json(request, env, 200, { ok: true });
  }

  if (method === "GET" && pathname === "/api/messages") {
    const user = await sessionUser(request, env);
    if (!user) return json(request, env, 401, { error: "Sign in with GitHub first" });
    return json(request, env, 200, { messages: await visibleMessages(env, user), owner: ownerLogin(env) });
  }

  if (method === "POST" && pathname === "/api/messages") {
    const user = await sessionUser(request, env);
    if (!user) return json(request, env, 401, { error: "Sign in with GitHub first" });
    const body = await readJson(request);
    const subject = cleanText(body.subject, 120) || "No subject";
    const text = cleanText(body.body, 4000);
    if (!text) return json(request, env, 400, { error: "Write a message first" });

    const now = Date.now();
    const hourAgo = new Date(now - 60 * 60 * 1000).toISOString();
    const recent = await env.DB.prepare(
      "SELECT COUNT(*) AS count FROM messages WHERE lower(login) = lower(?) AND created_at >= ?"
    )
      .bind(user.login, hourAgo)
      .first();
    if (recent && Number(recent.count) >= 30) {
      return json(request, env, 429, { error: "You are sending messages too fast. Try again later." });
    }

    const message = {
      id: crypto.randomUUID(),
      from: { login: user.login, avatar: user.avatar },
      subject,
      body: text,
      createdAt: new Date(now).toISOString(),
      read: false,
    };
    await env.DB.prepare(
      "INSERT INTO messages (id, login, avatar, subject, body, created_at, read) VALUES (?, ?, ?, ?, ?, ?, 0)"
    )
      .bind(message.id, user.login, user.avatar || "", subject, text, message.createdAt)
      .run();
    return json(request, env, 201, { message, messages: await visibleMessages(env, user) });
  }

  if (method === "POST" && pathname === "/api/messages/read") {
    const user = await sessionUser(request, env);
    if (!user) return json(request, env, 401, { error: "Sign in first" });
    if (user.role !== "owner") {
      return json(request, env, 403, { error: "Only the owner can mark messages as read" });
    }
    const body = await readJson(request);
    if (body.id) {
      await env.DB.prepare("UPDATE messages SET read = 1 WHERE id = ?").bind(String(body.id)).run();
    } else {
      await env.DB.prepare("UPDATE messages SET read = 1 WHERE read = 0").run();
    }
    return json(request, env, 200, { ok: true, messages: await visibleMessages(env, user) });
  }

  return json(request, env, 404, { error: "Not found" });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: corsHeaders(request, env) });
    }
    if (!url.pathname.startsWith("/api/")) {
      return new Response("ScreenGlass API is running.", {
        status: 200,
        headers: { "Content-Type": "text/plain; charset=utf-8", ...corsHeaders(request, env) },
      });
    }
    try {
      return await handleApi(request, env, url);
    } catch (error) {
      const status = Number(error.status) || 500;
      return json(request, env, status, { error: error.message || "Server error" });
    }
  },
};
