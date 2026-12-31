// 启动真实核心与 BFF，临时目录隔离仓库、运行状态与服务发现。
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { spawn } from 'node:child_process';
import net from 'node:net';
const root = resolve(import.meta.dirname, '../../..');
async function port() {
  const server = net.createServer();
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const value = server.address().port;
  await new Promise((r) => server.close(r));
  return value;
}
export async function startRuntime({ matcherSelect = 'latest' } = {}) {
  const work = await mkdtemp(resolve(tmpdir(), 'cassette-ui-'));
  await mkdir(resolve(work, 'runtime'));
  await mkdir(resolve(work, 'data'));
  await writeFile(resolve(work, 'data/upstreams.json'), JSON.stringify({ entries: [] }));
  const corePort = await port(),
    webPort = await port();
  const config = (await readFile(new URL('./fixture.toml', import.meta.url), 'utf8'))
    .replace('select = "latest"', `select = "${matcherSelect}"`)
    .replace('__ROOT__', work)
    .replace('__PORT__', corePort);
  await writeFile(resolve(work, 'config.toml'), config);
  const env = { ...process.env, XDG_RUNTIME_DIR: resolve(work, 'runtime') };
  const children = [];
  let logs = '';
  const run = (bin, args) => {
    const child = spawn(resolve(root, 'target/release', bin), args, {
      env,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    children.push(child);
    child.stdout.on('data', (data) => (logs += data));
    child.stderr.on('data', (data) => (logs += data));
    return child;
  };
  async function ready(url) {
    for (let i = 0; i < 150; i++) {
      try {
        if ((await fetch(url + '/healthz')).ok) return;
      } catch {}
      await new Promise((r) => setTimeout(r, 100));
    }
    throw new Error(logs);
  }
  const base = `http://127.0.0.1:${webPort}`,
    core = `http://127.0.0.1:${corePort}`;
  const stop = async () => {
    await Promise.all(
      children.map(
        (child) =>
          new Promise((r) => {
            if (child.exitCode !== null || child.signalCode !== null) return r();
            child.once('exit', r);
            child.kill();
          }),
      ),
    );
    await rm(work, { recursive: true, force: true });
  };
  let coreChild;
  try {
    coreChild = run('agent-cassette', ['--config', resolve(work, 'config.toml')]);
    await ready(core);
    run('agent-cassette-web', ['--listen', `127.0.0.1:${webPort}`, '--dist', resolve(root, 'web/dist')]);
    await ready(base);
  } catch (e) {
    await stop();
    throw e;
  }
  const restartCore = async () => {
    await new Promise((resolveExit) => {
      coreChild.once('exit', resolveExit);
      coreChild.kill();
    });
    coreChild = run('agent-cassette', ['--config', resolve(work, 'config.toml')]);
    await ready(core);
  };
  return { base, core, stop, restartCore };
}
export const script = {
  meta: {
    id: 'navigation-tape',
    name: 'Navigation tape',
    version: 1,
    created_at_us: 100,
    node_count: 1,
    source_session: 'navigation-session',
    provider: 'openai',
    model: 'test-model',
    tags: [],
  },
  nodes: [
    {
      match_key: { type: 'prefix', value: 'navigation' },
      response: {
        chunks: [{ delta: 'original-response', ts_ms: 0, tool_calls: [] }],
        ttft_ms: 1,
        tpot_ms: 1,
        finish_reason: 'stop',
      },
      weight: 1,
    },
  ],
};
