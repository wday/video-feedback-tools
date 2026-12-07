// Local-only ISF shader hot-reload preview server.
// Security note: binds strictly to 127.0.0.1 by default and restricts WebSocket
// upgrades to localhost origins. Only preview shaders you trust on your GPU.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { WebSocketServer } = require('ws');

const shaderPath = path.resolve(
  process.argv[2] || path.join(__dirname, '..', 'shaders', 'voronoi_reactive.fs')
);
const port = parseInt(process.env.PORT, 10) || 9000;
const host = process.env.HOST || '127.0.0.1';

const ROUTES = Object.assign(Object.create(null), {
  '/': {
    file: path.join(__dirname, 'index.html'),
    type: 'text/html; charset=utf-8',
  },
  '/lib/isf.js': {
    file: path.join(__dirname, 'isf-renderer.js'),
    type: 'application/javascript; charset=utf-8',
  },
  '/lib/lil-gui.js': {
    file: path.join(__dirname, 'node_modules', 'lil-gui', 'dist', 'lil-gui.umd.js'),
    type: 'application/javascript; charset=utf-8',
  },
  '/lib/lil-gui.css': {
    file: path.join(__dirname, 'node_modules', 'lil-gui', 'dist', 'lil-gui.css'),
    type: 'text/css; charset=utf-8',
  },
});

const ALLOWED_WS_ORIGINS = new Set([
  `http://localhost:${port}`,
  `http://127.0.0.1:${port}`,
  `http://[::1]:${port}`,
  `http://${host}:${port}`,
]);

function isAllowedWsOrigin(origin) {
  return typeof origin === 'string' && ALLOWED_WS_ORIGINS.has(origin);
}

const server = http.createServer((req, res) => {
  res.setHeader('X-Content-Type-Options', 'nosniff');

  let pathname;
  try {
    pathname = new URL(req.url || '/', `http://127.0.0.1:${port}`).pathname;
  } catch {
    res.writeHead(400, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Bad request');
    return;
  }

  if (pathname === '/shader') {
    fs.readFile(shaderPath, 'utf8', (err, data) => {
      if (err) {
        console.error(`Error reading shader ${shaderPath}:`, err);
        res.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
        res.end('Internal server error');
        return;
      }
      res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8' });
      res.end(data);
    });
    return;
  }

  if (Object.prototype.hasOwnProperty.call(ROUTES, pathname)) {
    const route = ROUTES[pathname];
    fs.readFile(route.file, (err, data) => {
      if (err) {
        console.error(`Error serving asset ${route.file}:`, err);
        res.writeHead(500, { 'Content-Type': 'text/plain; charset=utf-8' });
        res.end('Internal server error');
        return;
      }
      res.writeHead(200, { 'Content-Type': route.type });
      res.end(data);
    });
    return;
  }

  res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
  res.end('Not found');
});

const wss = new WebSocketServer({ noServer: true });

server.on('upgrade', (req, socket, head) => {
  if (!isAllowedWsOrigin(req.headers.origin)) {
    socket.write('HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n');
    socket.destroy();
    return;
  }
  wss.handleUpgrade(req, socket, head, (ws) => {
    wss.emit('connection', ws, req);
  });
});

// File watcher with debounce
let debounceTimer = null;
fs.watch(shaderPath, () => {
  clearTimeout(debounceTimer);
  debounceTimer = setTimeout(() => {
    console.log(`[${new Date().toLocaleTimeString()}] Shader changed, broadcasting reload`);
    for (const client of wss.clients) {
      if (client.readyState === 1) client.send('reload');
    }
  }, 100);
});

server.listen(port, host, () => {
  console.log(`ISF Preview (local only) -> http://${host}:${port}`);
  console.log(`Watching: ${shaderPath}`);
});
