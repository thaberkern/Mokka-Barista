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
