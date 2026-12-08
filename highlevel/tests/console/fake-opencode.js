#!/usr/bin/env node
// A stand-in for OpenCode under test. It answers the few commands the
// console runs, and for `run` it reads the settings it was handed, starts
// the MCP server they name, calls one tool and prints what the real one
// prints with `--format json`: a line for each part, and no line to end on.
'use strict';

const { spawn } = require('child_process');
const args = process.argv.slice(2);
const session = args.includes('--session') ? args[args.indexOf('--session') + 1] : 'ses_stand_in';
const say = (type, part) => process.stdout.write(JSON.stringify({ type, timestamp: Date.now(), sessionID: session, part }) + '\n');

if (args[0] === '--version') {
  console.log('0.0.0-stand-in');
} else if (args[0] === 'auth' && args[1] === 'list') {
  console.log(JSON.stringify([{ id: 'anthropic', name: 'Anthropic', connections: [{ type: 'api' }] }]));
} else if (args[0] === 'run' && args.includes('--format') && args.includes('--standalone')) {
  const config = JSON.parse(process.env.OPENCODE_CONFIG_CONTENT || '{}');
  const rules = config.permissions || [];
  const last = (action, resource) => rules.filter((r) => (r.action === action || r.action === '*') && new RegExp('^' + r.resource.split('*').map((s) => s.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*') + '$').test(resource)).pop();
  // What the console must have told it: no shell, and edits only under highlevel/native/.
  const kept = (last('shell', 'ls') || {}).effect === 'deny'
    && (last('edit', 'app/Models/Customer.php') || {}).effect === 'deny'
    && (last('edit', 'highlevel/native/total.php') || {}).effect === 'allow';
  let prompt = '';
  process.stdin.on('data', (d) => { prompt += d; });
  process.stdin.on('end', () => {
    const briefed = prompt.startsWith('You are working on an app built with Highlevel');
    say('step_start', { type: 'step-start' });
    if (!kept) {
      process.stdout.write(JSON.stringify({ type: 'error', timestamp: Date.now(), sessionID: session, error: { type: 'Unknown', message: 'The stand-in was not handed the limits it expects.' } }) + '\n');
      process.exit(1);
    }
    if (args.includes('--session')) {
      say('text', { type: 'text', text: 'Still here, in ' + session + (briefed ? ', and briefed again.' : ', without the brief again.') });
      say('step_finish', { type: 'step-finish', reason: 'stop', cost: 0.001, tokens: {} });
      return;
    }
    const server = config.mcp.servers.highlevel;
    const child = spawn(server.command[0], server.command.slice(1), { stdio: ['pipe', 'pipe', 'inherit'] });
    let buffer = '';
    const waiting = {};
    child.stdout.on('data', (d) => {
      buffer += d;
      let at;
      while ((at = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, at);
        buffer = buffer.slice(at + 1);
        if (!line.trim()) continue;
        const message = JSON.parse(line);
        if (waiting[message.id]) waiting[message.id](message);
      }
    });
    let next = 0;
    const ask = (method, params) => new Promise((resolve) => {
      const id = ++next;
      waiting[id] = resolve;
      child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
    });
    (async () => {
      await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'stand-in', version: '0' } });
      await ask('tools/list', {});
      say('text', { type: 'text', text: (briefed ? 'Briefed. ' : '') + 'Adding `gift_note` to **Order**.' });
      const input = { model: 'Order', field: 'gift_note:text?' };
      const result = (await ask('tools/call', { name: 'add_field', arguments: input })).result;
      const text = (result.content || []).map((c) => c.text || '').join('\n');
      say('tool_use', { type: 'tool', id: 'prt_1', tool: 'highlevel_add_field', state: result.isError ? { status: 'error', input, error: text } : { status: 'completed', input, output: text } });
      say('step_finish', { type: 'step-finish', reason: 'tool-calls', cost: 0.002, tokens: {} });
      say('step_start', { type: 'step-start' });
      say('text', { type: 'text', text: 'Done. Orders can carry a gift note.' });
      say('step_finish', { type: 'step-finish', reason: 'stop', cost: 0.001, tokens: {} });
      child.stdin.end();
    })();
  });
} else {
  process.exit(2);
}
