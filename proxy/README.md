# Studio Web — Cloudflare Worker Proxy (`/__rbx/*`)

Lightweight Cloudflare Worker that relays `/__rbx/<host>/<path>` requests to `*.roblox.com` and `*.rbxcdn.com` for Studio Web, matching `scripts/serve-web.mjs`.

- Streams request/response bodies (no buffering in Worker RAM)
- Never logs or stores `.ROBLOSECURITY` cookies
- Edge-caches unauthenticated `GET`/`HEAD` requests to `*.rbxcdn.com`
- Blocks disallowed hosts and untrusted cross-site browser origins

## 1. Point `studio.org` DNS to Cloudflare (Free Plan)

Right now `studio.org` uses Squarespace DNS. To route `web.studio.org/__rbx/*` through Cloudflare:

1. Create/log into a free Cloudflare account at <https://dash.cloudflare.com>.
2. Click **Add a domain** → enter `studio.org` → pick the **Free** plan.
3. Cloudflare will give you two nameservers (e.g. `*.ns.cloudflare.com`).
4. In Squarespace Domains → `studio.org` → **DNS → Domain Nameservers**, switch from Squarespace nameservers to the two Cloudflare nameservers.
5. Wait for Cloudflare to show `studio.org` as **Active** (usually 5–30 minutes).

## 2. Deploy the Worker

From this `proxy/` directory:

```bash
cd proxy
npm test              # run local unit tests
npx wrangler login    # opens browser to authorize Cloudflare
npx wrangler deploy   # deploys to https://studio-rbx-proxy.<your-subdomain>.workers.dev
```

Verify the deployment right away:

```bash
curl https://studio-rbx-proxy.<your-subdomain>.workers.dev/__rbx_health
# -> ok
```

## 3. Attach It to `web.studio.org`

Once `studio.org` is active on Cloudflare and you've picked your static host for `web.studio.org`:

- **Same-origin route (recommended — zero changes in `web/index.html`):**
  1. Point `web.studio.org` to your static host in Cloudflare DNS with the **orange cloud (Proxied)** enabled.
  2. Uncomment the `[[routes]]` entries in `wrangler.toml`:
     ```toml
     [[routes]]
     pattern = "web.studio.org/__rbx/*"
     zone_name = "studio.org"
     ```
  3. Run `npx wrangler deploy`.

- **Separate subdomain (e.g. `proxy.studio.org`):**
  1. Uncomment the `proxy.studio.org/*` `custom_domain = true` route in `wrangler.toml` and deploy.
  2. Point `window.__rswRbxFetch` in `web/index.html` to `https://proxy.studio.org/__rbx/`.
