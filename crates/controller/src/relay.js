// The relay af-remote runs as af-llama on BladeRunner14 for a `relay` seat (B-65): it forwards
// each request to UPSTREAM with the laptop's vLLM key as a bearer token, so the rig reaches only
// af-llama on af-g and never holds the key. The key arrives as VLLM_API_KEY from the container's
// --env-file, never in an argv. Ported from the laptop's docker stand-in of 2026-12-06.
const http = require("http");
const target = new URL(process.env.UPSTREAM);
const key = process.env.VLLM_API_KEY;
http.createServer((req, res) => {
  const headers = { ...req.headers, host: target.host, authorization: `Bearer ${key}` };
  const up = http.request({ hostname: target.hostname, port: target.port, path: req.url, method: req.method, headers }, (r) => {
    res.writeHead(r.statusCode, r.headers);
    r.pipe(res);
  });
  up.on("error", (e) => { if (!res.headersSent) res.writeHead(502); res.end(String(e.message)); });
  req.pipe(up);
}).listen(8080, "0.0.0.0");
