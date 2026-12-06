#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// PARSIMONIA - output filter: drops tool progress lines, keeps errors/warnings/summary + tail.
// The complete output is written to a private log as it arrives, so nothing is lost even
// when the command is killed by a timeout before the filter can print.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const MAX_LINES = Number(process.env.PARSIMONIA_MAX_LINES || 200);
const TAIL = Number(process.env.PARSIMONIA_TAIL || 40);
const MAX_KEY = Number(process.env.PARSIMONIA_MAX_KEY || 80);
const ANNOUNCE_AFTER_MS = 20000;
const CTX = 3;

// Only lines in the exact shape the build tools print them. Cargo right-aligns its status
// words, so they always start with whitespace; a program's own "Updating..." line does not.
const NOISE = /^(?:\s+(?:Compiling|Checking|Fresh|Downloaded|Downloading|Documenting|Locking|Adding|Updating|Blocking|Waiting) \S|(?:Collecting|Using cached|Requirement already satisfied:|Downloading) \S|(?:Get|Hit|Ign):\d+ |Fetched \d|Reading package lists|Reading state information|Building dependency tree|(?:Unpacking|Setting up|Preparing to unpack|Selecting previously unselected) \S|npm (?:warn|notice) |added \d+ packages|\[\s*\d+%\] |Step \d+\/\d+ : |#\d+ (?:sha256:|extracting |transferring |CACHED|DONE ))/;
const KEY = /(\berror\b|error\[E\d+\]|^warning: unused|\bFAILED\b|\bFAIL\b|panicked at|^failures:|^test result:|Traceback \(most recent|AssertionError|^E\s{2,}|✗|✖|\bfatal\b|undefined reference|cannot find|not found|Segmentation fault|npm ERR!|^---- .* ----$)/i;

if (process.env.PARSIMONIA_OFF === '1') {
  process.stdin.pipe(process.stdout);
} else {
  // Logs live in the user's own folder, never in a shared temp directory.
  let logPath = '';
  let fd = null;
  try {
    const dir = path.join(process.env.CLAUDE_CONFIG_DIR || path.join(os.homedir(), '.claude'), 'parsimonia', 'logs');
    fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
    for (const f of fs.readdirSync(dir)) { // remove only our own logs, and only when older than 2 days
      if (!/^[\d-]+\.log$/.test(f)) continue;
      const p = path.join(dir, f);
      if (Date.now() - fs.statSync(p).mtimeMs > 2 * 864e5) fs.rmSync(p, { force: true });
    }
    logPath = path.join(dir, `${Date.now()}-${process.pid}.log`).replace(/\\/g, '/');
    fd = fs.openSync(logPath, 'wx', 0o600);
  } catch { logPath = ''; fd = null; }

  let announced = false;
  const timer = setTimeout(() => {
    if (!logPath) return;
    announced = true;
    process.stdout.write(`[parsimonia] still running; output so far: ${logPath} (grep it if this command times out)\n`);
  }, ANNOUNCE_AFTER_MS);

  const chunks = [];
  process.stdin.on('data', (c) => {
    chunks.push(c);
    if (fd !== null) { try { fs.writeSync(fd, c); } catch { /* log is best-effort */ } }
  });
  process.stdin.on('end', () => {
    clearTimeout(timer);
    if (fd !== null) { try { fs.closeSync(fd); } catch { /* ignore */ } }
    const full = Buffer.concat(chunks).toString('utf8');
    const clean = full.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, '').replace(/[^\n]*\r(?!\n)/g, '').replace(/\r\n/g, '\n');
    const all = clean.split('\n');
    const lines = all.filter((l) => !NOISE.test(l));
    while (lines.length && lines[lines.length - 1].trim() === '') lines.pop();

    const finish = (text, keepLog) => {
      if (logPath) {
        try { if (keepLog) fs.writeFileSync(logPath, clean); else fs.rmSync(logPath, { force: true }); } catch { /* ignore */ }
      }
      process.stdout.write(text);
    };
    if (lines.length <= MAX_LINES) return finish(lines.join('\n') + '\n', announced);

    const keep = new Set();
    let keyCount = 0;
    for (let i = 0; i < lines.length && keyCount < MAX_KEY; i++) {
      if (KEY.test(lines[i])) {
        for (let j = i; j <= Math.min(i + CTX, lines.length - 1); j++) {
          if (!keep.has(j)) { keep.add(j); keyCount++; }
        }
      }
    }
    for (let i = Math.max(0, lines.length - TAIL); i < lines.length; i++) keep.add(i);
    for (let i = 0; i < Math.min(5, lines.length); i++) keep.add(i);

    const out = [];
    let next = 0;
    for (const i of [...keep].sort((a, b) => a - b)) {
      if (i > next) out.push(`... [${i - next} lines omitted]`);
      out.push(lines[i]);
      next = i + 1;
    }
    out.push(`[parsimonia] ${all.length} lines -> ${out.length}.` +
      (logPath ? ` Full log: ${logPath} (grep it; do not cat it).` : '') +
      ' Append " #raw" to the command for unfiltered output.');
    finish(out.join('\n') + '\n', true);
  });
}
