// Loaded by FoxGarden into each `node` of a program that it debugs, before the
// program's own code: opens Node's inspector on a free port, tells FoxGarden which,
// and waits for the debugger. `NODE_OPTIONS` hands it on to the processes that the
// program starts, which do the same.
'use strict';
const { isMainThread, Worker } = require('worker_threads');
const editor = Number(process.env.FOXGARDEN_DEBUG_PORT);
const program = String(process.argv[1] || '').split(/[\\/]/).pop();
// They only start the program.
const isManager = /^(npm|npx|pnpm|pnpx|yarn|yarnpkg|corepack)(-cli)?(\.[cm]?js)?$/.test(program);
const inspector = require('inspector');
// `node --test` has none itself, only the processes it runs the tests in.
const canBeDebugged = () => {
  try {
    if (!inspector.url()) inspector.open(0, '127.0.0.1');
    return true;
  } catch {
    return false;
  }
};
if (isMainThread && editor && !isManager && canBeDebugged()) {
  const message = JSON.stringify({ port: Number(new URL(inspector.url()).port), name: `${program || 'node'} (${process.pid})` });
  // Nothing can be sent while this thread waits, so another one does.
  const told = new Int32Array(new SharedArrayBuffer(4));
  const send = `
    const { editor, message, told } = require('worker_threads').workerData;
    const answer = (isTold) => {
      Atomics.compareExchange(told, 0, 0, isTold ? 1 : 2);
      Atomics.notify(told, 0);
    };
    require('net').connect(editor, '127.0.0.1').on('error', () => answer(false)).end(message, (error) => answer(!error));`;
  new Worker(send, { eval: true, env: {}, execArgv: [], workerData: { editor, message, told } }).unref();
  Atomics.wait(told, 0, 0, 5000);
  // Without FoxGarden the program runs as it would by itself.
  if (Atomics.load(told, 0) === 1) inspector.waitForDebugger();
}
