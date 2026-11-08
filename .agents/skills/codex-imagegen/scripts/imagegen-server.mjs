#!/usr/bin/env node
// codex-imagegen MCP server (stdio).
// Exposes Codex's built-in image_gen tool to Claude Code by driving
// `codex exec --json` (uses the ChatGPT login — no OPENAI_API_KEY needed)
// and returning the saved PNG path.
import { spawn, execFileSync } from 'node:child_process';
import { copyFile, mkdir, readdir, stat } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, isAbsolute, join, resolve } from 'node:path';
import process from 'node:process';

const SERVER_NAME = 'codex-imagegen';
const SERVER_VERSION = '0.1.0';
const DEFAULT_MODEL = process.env.CODEX_IMAGE_MODEL ?? 'gpt-5.6-sol';
const CODEX_HOME = process.env.CODEX_HOME ?? join(homedir(), '.codex');
const DEFAULT_DEST_DIR = join(tmpdir(), 'codex-imagegen');

function resolveCodexBin() {
  if (process.env.CODEX_BIN) return process.env.CODEX_BIN;
  try {
    const found = execFileSync('which', ['codex'], { encoding: 'utf8' }).trim().split('\n')[0];
    if (found) return found;
  } catch {}
  for (const p of ['/opt/homebrew/bin/codex', join(homedir(), '.nvm/versions/node/v24.6.0/bin/codex')]) {
    try {
      execFileSync('test', ['-x', p]);
      return p;
    } catch {}
  }
  throw new Error('codex CLI not found. Install it or set CODEX_BIN.');
}

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}
function result(id, value) {
  send({ jsonrpc: '2.0', id, result: value });
}
function error(id, code, message) {
  send({ jsonrpc: '2.0', id, error: { code, message } });
}

const TOOLS = [
  {
    name: 'generate',
    description: 'Generate a raster image with Codex built-in image generation. Returns the saved PNG path. Uses the ChatGPT login via the codex CLI; no API key needed.',
    inputSchema: {
      type: 'object',
      properties: {
        prompt: { type: 'string', description: 'Image description. Be specific: subject, style/medium, composition, lighting, constraints.' },
        dest_path: { type: 'string', description: 'Absolute destination for the final PNG. Defaults to a timestamped file under the OS tmp dir.' },
        model: { type: 'string', description: `Codex model (default ${DEFAULT_MODEL}). Must support image generation with a ChatGPT account.` },
        timeout_sec: { type: 'number', description: 'Max seconds to wait (default 300, max 1200).' },
      },
      required: ['prompt'],
    },
  },
  {
    name: 'edit',
    description: 'Edit existing image(s) with Codex built-in image editing. Input images are attached to the session first. Returns the saved PNG path.',
    inputSchema: {
      type: 'object',
      properties: {
        prompt: { type: 'string', description: 'Edit instruction. State invariants explicitly (change only X; keep Y unchanged).' },
        image_paths: { type: 'array', description: 'Absolute paths of input images.', items: { type: 'string' } },
        dest_path: { type: 'string', description: 'Absolute destination for the final PNG. Defaults to a timestamped file under the OS tmp dir.' },
        model: { type: 'string', description: `Codex model (default ${DEFAULT_MODEL}).` },
        timeout_sec: { type: 'number', description: 'Max seconds to wait (default 300, max 1200).' },
      },
      required: ['prompt', 'image_paths'],
    },
  },
];

function destFor(requested) {
  if (requested) return isAbsolute(requested) ? requested : resolve(process.cwd(), requested);
  return join(DEFAULT_DEST_DIR, `img-${new Date().toISOString().replace(/[:.]/g, '-')}.png`);
}

async function newestPng(dir) {
  const entries = await readdir(dir).catch(() => []);
  let best = null;
  for (const e of entries) {
    if (!e.endsWith('.png')) continue;
    const p = join(dir, e);
    const st = await stat(p).catch(() => null);
    if (!st) continue;
    if (!best || st.mtimeMs > best.mtimeMs) best = { path: p, mtimeMs: st.mtimeMs };
  }
  return best?.path ?? null;
}

function runCodex({ model, imagePaths, prompt, timeoutMs }) {
  return new Promise((resolvePromise, reject) => {
    let codexBin;
    try {
      codexBin = resolveCodexBin();
    } catch (cause) {
      reject(cause);
      return;
    }
    const args = ['exec', '--skip-git-repo-check', '-C', tmpdir(), '--json', '-m', model];
    for (const img of imagePaths) args.push('-i', img);
    args.push(prompt);
    const child = spawn(codexBin, args, {
      cwd: tmpdir(),
      env: { ...process.env, CODEX_HOME },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let threadId = null;
    let savedMarker = null;
    const failures = [];
    let stderrTail = '';
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      reject(new Error(`codex exec timed out after ${Math.round(timeoutMs / 1000)}s`));
    }, timeoutMs);
    const finish = fn => (...a) => {
      clearTimeout(timer);
      fn(...a);
    };
    const done = finish(resolvePromise);
    const fail = finish(reject);
    const lines = createInterface({ input: child.stdout });
    lines.on('line', line => {
      let msg;
      try {
        msg = JSON.parse(line);
      } catch {
        return;
      }
      if (msg.type === 'thread.started' && msg.thread_id) threadId = msg.thread_id;
      if (msg.type === 'item.completed' && msg.item?.type === 'agent_message' && typeof msg.item.text === 'string') {
        const m = msg.item.text.match(/SAVED:(\S+)/);
        if (m) savedMarker = m[1];
      }
      if (msg.type === 'turn.failed' || msg.type === 'error') {
        failures.push(msg.error?.message ?? msg.message ?? JSON.stringify(msg).slice(0, 500));
      }
      if (msg.type === 'item.completed' && msg.item?.type === 'error') {
        failures.push(msg.item.message ?? JSON.stringify(msg.item).slice(0, 500));
      }
    });
    child.stderr.on('data', chunk => {
      stderrTail = (stderrTail + chunk.toString()).slice(-4000);
    });
    child.once('error', err => fail(err));
    child.once('close', code => {
      if (code !== 0 && !threadId && failures.length === 0) {
        fail(new Error(`codex exec exited ${code}. ${stderrTail.slice(-500)}`));
        return;
      }
      done({ threadId, savedMarker, failures, exitCode: code, stderrTail });
    });
  });
}

async function handleGenerateOrEdit(name, args) {
  const prompt = args.prompt;
  if (!prompt || typeof prompt !== 'string') throw new Error(`${name} requires a prompt string`);
  const imagePaths = name === 'edit' ? args.image_paths ?? [] : [];
  if (name === 'edit' && (!Array.isArray(imagePaths) || imagePaths.length === 0)) {
    throw new Error('edit requires at least one image_paths entry');
  }
  for (const p of imagePaths) {
    const st = await stat(p).catch(() => null);
    if (!st?.isFile()) throw new Error(`Input image not found: ${p}`);
  }
  const dest = destFor(args.dest_path);
  await mkdir(dirname(dest), { recursive: true });
  const model = args.model ?? DEFAULT_MODEL;
  const timeoutMs = Math.min(Math.max((args.timeout_sec ?? 300) * 1000, 30000), 1200000);

  const saveInstruction = name === 'edit'
    ? `Edit the attached image(s) as instructed. When done, copy the final selected PNG to exactly this path: ${dest} (use cp, create parent dirs if needed), then reply with only: SAVED:${dest}`
    : `Generate the image. When done, copy the final selected PNG to exactly this path: ${dest} (use cp, create parent dirs if needed), then reply with only: SAVED:${dest}`;
  const fullPrompt = `${prompt}\n\n[${saveInstruction}]`;

  const { threadId, savedMarker, failures, exitCode, stderrTail } = await runCodex({
    model, imagePaths, prompt: fullPrompt, timeoutMs,
  });

  // Path 1: model reported the copy.
  if (savedMarker) {
    const st = await stat(savedMarker).catch(() => null);
    if (st?.isFile()) {
      if (savedMarker !== dest) await copyFile(savedMarker, dest).catch(() => {});
      return { path: dest, source: savedMarker, mode: name, model };
    }
  }
  // Path 2: dest exists (model copied but reply parsing missed).
  {
    const st = await stat(dest).catch(() => null);
    if (st?.isFile()) return { path: dest, source: dest, mode: name, model };
  }
  // Path 3: newest PNG from this thread's default output dir.
  if (threadId) {
    const fallback = await newestPng(join(CODEX_HOME, 'generated_images', threadId));
    if (fallback) {
      await copyFile(fallback, dest);
      return { path: dest, source: fallback, mode: name, model };
    }
  }
  const detail = failures.length ? ` Failures: ${failures.join(' | ').slice(0, 1000)}` : '';
  throw new Error(`Image ${name} finished (exit ${exitCode}) but no PNG was produced.${detail} Stderr: ${stderrTail.slice(-500)}`);
}

async function handleRequest(message) {
  const { id, method, params = {} } = message;
  try {
    if (method === 'initialize') {
      result(id, {
        protocolVersion: params.protocolVersion ?? '2025-06-18',
        capabilities: { tools: { listChanged: false } },
        serverInfo: { name: SERVER_NAME, version: SERVER_VERSION },
        instructions: 'Generate or edit raster images through the Codex built-in image tool.',
      });
      return;
    }
    if (method === 'ping') {
      result(id, {});
      return;
    }
    if (method === 'notifications/initialized') return;
    if (method === 'tools/list') {
      result(id, { tools: TOOLS });
      return;
    }
    if (method === 'tools/call') {
      if (!['generate', 'edit'].includes(params.name)) {
        error(id, -32602, `Unknown imagegen tool: ${params.name}`);
        return;
      }
      try {
        const out = await handleGenerateOrEdit(params.name, params.arguments ?? {});
        result(id, { content: [{ type: 'text', text: `Image saved to ${out.path} (source: ${out.source}, model: ${out.model})` }], _meta: out });
      } catch (cause) {
        error(id, -32000, cause?.message ?? String(cause));
      }
      return;
    }
    error(id, -32601, `Method not found: ${method}`);
  } catch (cause) {
    error(id, -32000, cause?.message ?? String(cause));
  }
}

const input = createInterface({ input: process.stdin });
input.on('line', line => {
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    return;
  }
  if (message.id !== undefined && message.method) void handleRequest(message);
  else if (message.method) void handleRequest(message);
});
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.on(signal, () => process.exit(0));
}
