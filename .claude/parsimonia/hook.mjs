#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// PARSIMONIA - PreToolUse hook: pipes noisy build/test/install commands through trim.mjs.
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url)).replace(/\\/g, '/');
const pass = () => { process.stdout.write('{}'); process.exit(0); };

let raw = '';
process.stdin.setEncoding('utf8');
for await (const c of process.stdin) raw += c;

let inp;
try { inp = JSON.parse(raw); } catch { pass(); }
if (inp.tool_name !== 'Bash') pass();
const ti = inp.tool_input || {};
const cmd = String(ti.command || '').trim();
if (!cmd || ti.run_in_background) pass();

// Optional "cd <dir> &&" prefix, then exactly one simple command.
const m = cmd.match(/^(cd\s+(?:"[^"]+"|'[^']+'|[\w.\/~-]+)\s*&&\s*)?([\s\S]+)$/);
const prefix = m[1] || '';
const body = m[2];
// Any composition, redirection, substitution or comment: leave untouched.
// (So appending " #raw" to a command is the escape hatch for unfiltered output.)
if (/[;&|<>`$#\\\n\r]/.test(body)) pass();

const NOISY = new RegExp('^(?:' + [
  'cargo\\s+(?:\\+[\\w.-]+\\s+)?(?:build|b|check|c|test|t|clippy|doc|bench|install|update|fetch|nextest|tauri)',
  '(?:npm|pnpm|yarn|bun)\\s+(?:test|t|install|i|ci|add|run|build|exec)',
  'npx\\s+\\S+', 'pytest', 'python3?\\s+-m\\s+(?:pytest|pip|unittest)', 'pip3?\\s+install',
  'go\\s+(?:test|build|vet|mod)', 'make', 'cmake', 'ninja', '\\./gradlew', 'gradle', 'mvn',
  'docker\\s+(?:build|pull|compose\\s+build)', '(?:sudo\\s+)?apt(?:-get)?\\s+(?:install|update|upgrade)',
  'flutter\\s+(?:build|test|pub)', 'dotnet\\s+(?:build|test)',
].join('|') + ')(?:\\s|$)');
if (!NOISY.test(body)) pass();

// Bare path when it only has safe characters (so a permission rule can match it literally),
// otherwise double-quoted with shell metacharacters escaped.
const word = (p) => (/^[\w./:-]+$/.test(p) ? p : `"${p.replace(/[\\"$`]/g, '\\$&')}"`);
const command = `${prefix}set -o pipefail && ${body} 2>&1 | node ${word(`${here}/trim.mjs`)}`;
process.stdout.write(JSON.stringify({
  hookSpecificOutput: { hookEventName: 'PreToolUse', updatedInput: { ...ti, command } },
}));
