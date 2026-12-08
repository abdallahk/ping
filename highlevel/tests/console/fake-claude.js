#!/usr/bin/env node
// A stand-in for Claude Code under test. It answers the few commands the
// console runs, and for a request it starts the MCP server it was given,
// calls one tool and prints what the real one prints: lines of stream-json.
'use strict';

const { spawn } = require('child_process');
const path = require('path');
const args = process.argv.slice(2);
const say = (message) => process.stdout.write(JSON.stringify(message) + '\n');

if (args[0] === '--version') {
  console.log('0.0.0 (stand-in)');
} else if (args[0] === 'auth' && args[1] === 'status') {
  console.log(JSON.stringify({ loggedIn: true, authMethod: 'claude.ai', apiProvider: 'firstParty' }));
} else if (args.includes('-p')) {
  const config = JSON.parse(args[args.indexOf('--mcp-config') + 1]).mcpServers.highlevel;
  let prompt = '';
  process.stdin.on('data', (d) => { prompt += d; });
  process.stdin.on('end', () => {
    // Files attached: read the first, from the folder it was let into, and say what it holds.
    const listed = prompt.match(/^- (\/.+) \((?:text|image|pdf), [^)]+\)$/m);
    if (listed) {
      const file = listed[1];
      const folder = path.dirname(file);
      const letIn = args[args.indexOf('--add-dir') + 1] === folder && args.includes('Read(/' + folder + '/**)');
      const first = require('fs').readFileSync(file, 'utf8').split('\n')[0];
      say({ type: 'system', subtype: 'init', session_id: 'stand-in-session', model: 'stand-in', tools: [], mcp_servers: [{ name: 'highlevel', status: 'connected' }] });
      say({ type: 'assistant', message: { content: [{ type: 'text', text: (letIn ? 'Read it, from a folder I was let into: ' : 'Read it, from a folder I was not let into: ') + first }] } });
      say({ type: 'result', subtype: 'success', is_error: false, result: 'Done.', session_id: 'stand-in-session', num_turns: 1, duration_ms: 300, total_cost_usd: 0 });
      return;
    }
    const server = spawn(config.command, config.args, { stdio: ['pipe', 'pipe', 'inherit'] });
    let buffer = '';
    const waiting = {};
    server.stdout.on('data', (d) => {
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
      server.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
    });
    (async () => {
      await ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'stand-in', version: '0' } });
      const tools = (await ask('tools/list', {})).result.tools.map((t) => 'mcp__highlevel__' + t.name);
      say({ type: 'system', subtype: 'init', session_id: 'stand-in-session', model: 'stand-in', tools, mcp_servers: [{ name: 'highlevel', status: 'connected' }] });
      const input = { model: 'Customer', field: 'phone:text?' };
      say({ type: 'assistant', message: { content: [{ type: 'text', text: 'Adding `phone` to **Customer**, as asked: ' + prompt.trim() }, { type: 'tool_use', id: 't1', name: 'mcp__highlevel__add_field', input }] } });
      const result = (await ask('tools/call', { name: 'add_field', arguments: input })).result;
      say({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 't1', is_error: !!result.isError, content: result.content }] } });
      say({ type: 'assistant', message: { content: [{ type: 'text', text: 'Done. Customer now has an optional phone number.' }] } });
      say({ type: 'result', subtype: 'success', is_error: false, result: 'Done.', session_id: 'stand-in-session', num_turns: 2, duration_ms: 1200, total_cost_usd: 0 });
      server.stdin.end();
    })();
  });
} else {
  process.exit(2);
}
