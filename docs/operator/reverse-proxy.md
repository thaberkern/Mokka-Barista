# Reverse Proxy & HTTPS

In production, expose Mokka Barista behind a TLS-terminating reverse proxy using three hostnames (recommended):

- `cloud.example.com` → `crema:3001` (Web UI)
- `files.example.com` → `boiler:8080` (WebDAV, TUS, `drip`, MCP `/mcp`)
- `office.example.com` → `collabora:9980` (Collabora Online + WebSockets)

Set these matching values in `.env`:

```env
PUBLIC_BOILER_URL=https://files.example.com
COLLABORA_SERVER_NAME=office.example.com
COLLABORA_SSL_TERMINATION=true
COLLABORA_FRAME_ANCESTORS=https://cloud.example.com
```

## Client addresses and the login rate limit

`boiler` counts failed logins per client address and username (10 per 5 minutes). Behind a reverse proxy every request seems to come from the proxy, so tell the services to take the address from the proxy's headers instead:

```bash
# .env
CREMA_TRUST_PROXY_HEADERS=true    # web UI behind the proxy
BOILER_TRUST_PROXY_HEADERS=true   # only if boiler is reachable solely through the proxy
```

With this setting the **right-most** `X-Forwarded-For` entry counts: the one your proxy appended. Caddy, Traefik and the Nginx examples below all append the client address. Leave the setting off while a port is published directly (as `8080` and `3001` are in the default `compose.yaml`): a client could then forge the header and get a fresh budget for every attempt. In that case, bind the published ports to `127.0.0.1` (for example `"127.0.0.1:8080:8080"`) so only the proxy can reach them.

Logins through the web UI are not affected by `boiler`'s setting: `crema` passes the browser's address to `boiler` in its own header, authenticated with the service token.

## Caddy

Caddy automatically obtains Let's Encrypt certificates and handles WebSockets and streaming uploads out of the box:

```caddyfile
cloud.example.com {
    reverse_proxy 127.0.0.1:3001
}

files.example.com {
    reverse_proxy 127.0.0.1:8080 {
        flush_interval -1
    }
}

office.example.com {
    reverse_proxy 127.0.0.1:9980
}
```

## Traefik

If you already run **Traefik v3** on Docker with a shared proxy network (e.g. `proxy`) and a Let's Encrypt `certresolver` (e.g. `letsencrypt`), add a `compose.override.yaml` next to `compose.yaml`. Traefik handles WebSockets for Collabora Online and streaming TUS/WebDAV uploads automatically:

```yaml
networks:
  proxy:
    external: true

services:
  crema:
    networks:
      - default
      - proxy
    labels:
      - "traefik.enable=true"
      - "traefik.docker.network=proxy"
      - "traefik.http.routers.mokka-web.rule=Host(`cloud.example.com`)"
      - "traefik.http.routers.mokka-web.entrypoints=websecure"
      - "traefik.http.routers.mokka-web.tls.certresolver=letsencrypt"
      - "traefik.http.services.mokka-web.loadbalancer.server.port=3001"

  boiler:
    networks:
      - default
      - proxy
    labels:
      - "traefik.enable=true"
      - "traefik.docker.network=proxy"
      - "traefik.http.routers.mokka-files.rule=Host(`files.example.com`)"
      - "traefik.http.routers.mokka-files.entrypoints=websecure"
      - "traefik.http.routers.mokka-files.tls.certresolver=letsencrypt"
      - "traefik.http.services.mokka-files.loadbalancer.server.port=8080"
      - "traefik.http.services.mokka-files.loadbalancer.responseforwarding.flushinterval=-1"

  collabora:
    networks:
      - default
      - proxy
    labels:
      - "traefik.enable=true"
      - "traefik.docker.network=proxy"
      - "traefik.http.routers.mokka-office.rule=Host(`office.example.com`)"
      - "traefik.http.routers.mokka-office.entrypoints=websecure"
      - "traefik.http.routers.mokka-office.tls.certresolver=letsencrypt"
      - "traefik.http.services.mokka-office.loadbalancer.server.port=9980"
```

Start the stack as usual (`docker compose up -d` automatically merges `compose.override.yaml`). Make sure your Traefik entrypoint does not impose a restrictive `maxRequestBodyBytes` middleware on `boiler` or `crema`, so large TUS and WebDAV uploads succeed.

## Nginx

For Nginx, disable request buffering and body size limits for large TUS/WebDAV uploads, and enable WebSocket upgrades for Collabora Online:

```nginx
# Web UI (crema)
server {
    listen 443 ssl http2;
    server_name cloud.example.com;
    # ssl_certificate / ssl_certificate_key ...

    client_max_body_size 0;

    location / {
        proxy_pass http://127.0.0.1:3001;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_request_buffering off;
    }
}

# API, WebDAV, TUS & MCP (boiler)
server {
    listen 443 ssl http2;
    server_name files.example.com;
    # ssl_certificate / ssl_certificate_key ...

    client_max_body_size 0;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_request_buffering off;
        proxy_buffering off;
    }
}

# Collabora Online (WOPI & WebSockets)
server {
    listen 443 ssl http2;
    server_name office.example.com;
    # ssl_certificate / ssl_certificate_key ...

    location ^~ /browser {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Host $http_host;
    }

    location ^~ /hosting/discovery {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Host $http_host;
    }

    location ^~ /hosting/capabilities {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Host $http_host;
    }

    location ~ ^/cool/(.*)/ws$ {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "Upgrade";
        proxy_set_header Host $http_host;
        proxy_read_timeout 36000s;
    }

    location ~ ^/(c|l)ool {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Host $http_host;
    }

    location ^~ /cool/adminws {
        proxy_pass http://127.0.0.1:9980;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "Upgrade";
        proxy_set_header Host $http_host;
        proxy_read_timeout 36000s;
    }
}
```
