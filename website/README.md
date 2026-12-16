# ScreenGlass website

Local preview of the ScreenGlass landing page. Static files plus a tiny
zero-dependency Node.js server for GitHub sign-in and messages.

## Run locally

```powershell
node website/server/server.js
# open http://127.0.0.1:4173
```

You need Node.js 18 or newer. By default the server writes messages to
`website/data/messages.json` (git-ignored).

### Preview sign-in (no OAuth app needed)

When `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` are not set, the server enables
a **local preview sign-in** on the Contact tab:

- sign in with `mreclick` → you are the owner and see the Inbox with every
  message from other users;
- sign in with any other GitHub-like login (e.g. `test-user`) → you can send a
  message, and only your own messages are listed.

The preview sign-in is for local development only.

### Real GitHub sign-in

1. Create an OAuth App: GitHub → Settings → Developer settings → OAuth Apps → New OAuth App.
2. Homepage URL: `https://your-domain.example`
3. Authorization callback URL: `https://your-domain.example/api/auth/github/callback`
4. Start the server with:

```powershell
$env:PUBLIC_URL = "https://your-domain.example"
$env:GITHUB_CLIENT_ID = "..."
$env:GITHUB_CLIENT_SECRET = "..."
$env:OWNER_LOGIN = "mreclick"   # default
node website/server/server.js
```

With OAuth configured the preview sign-in is automatically disabled (set
`ALLOW_DEV_LOGIN=1` only if you really need it). The callback must match
`PUBLIC_URL` exactly; behind a reverse proxy `HOST=0.0.0.0` and
`PORT=4173` are respected.

### Вход через GitHub (кратко)

1. Открой GitHub → Settings → Developer settings → OAuth Apps → **New OAuth App**.
2. **Homepage URL**: адрес сайта, например `https://screenglass.example`.
3. **Authorization callback URL**: `https://screenglass.example/api/auth/github/callback`.
4. После создания нажми **Generate a new client secret** и сохрани оба значения.
5. Запусти сервер с переменными:

```powershell
$env:PUBLIC_URL = "https://screenglass.example"
$env:GITHUB_CLIENT_ID = "Iv1..."
$env:GITHUB_CLIENT_SECRET = "..."
$env:OWNER_LOGIN = "mreclick"
node website/server/server.js
```

На сайте появится кнопка **Sign in with GitHub**. Обычный пользователь
видит только свои сообщения, а аккаунт `OWNER_LOGIN` (`mreclick`) — всю
входящую почту во вкладке Contact.

## Environment

| Variable | Default | Purpose |
| --- | --- | --- |
| `PORT` | `4173` | HTTP port |
| `HOST` | `127.0.0.1` | Bind address |
| `PUBLIC_URL` | derived from request | Public origin used for the OAuth callback |
| `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` | — | Enable GitHub OAuth |
| `OWNER_LOGIN` | `mreclick` | GitHub login that sees the full Inbox |
| `ALLOW_DEV_LOGIN` | off | Allow preview sign-in even when OAuth is set |
| `DATA_DIR` | `website/data` | Where `messages.json` is stored |
| `GH_TOKEN` | — | Optional token for higher GitHub API limits on `/api/release` |

## What the server exposes

- `GET /api/config` — which sign-in methods are available
- `GET /api/me` — current user (login, avatar, role)
- `GET /api/auth/github` + `/api/auth/github/callback` — OAuth flow
- `POST /api/auth/dev`, `POST /api/auth/logout`
- `GET /api/messages` — only your own messages; the owner sees all
- `POST /api/messages` — send a message (body ≤ 4000 chars, subject ≤ 120 chars)
- `POST /api/messages/read` — owner marks one or all messages read
- `GET /api/release` — latest ScreenGlass release + Windows installer SHA-256

## Deploying

### GitHub Pages (live static site)

The workflow `.github/workflows/pages.yml` publishes the `website/` folder to
GitHub Pages on every push to `main`:

**https://mreclick.github.io/ScreenGlass/**

GitHub Pages only serves static files: downloads, release info, SHA-256 and
screenshots work there, while GitHub sign-in and the private contact system
need the Node server below (the page detects the static hosting and hides the
local preview sign-in).

### Node host (with GitHub OAuth and messages)

Any host that runs Node.js 18+ works (VPS, Render, Railway, Fly.io). Persist
the `DATA_DIR` volume so messages survive restarts, set `PUBLIC_URL` and the
GitHub OAuth variables, and put it behind HTTPS.

## Notes

- Sessions are kept in memory; restarting the server signs everyone out.
- Messages are stored in a plain JSON file. Back it up if you care about them.
- The contact system never publishes messages: other visitors only ever see
  their own messages, and only the owner login (`mreclick`) gets the Inbox.
