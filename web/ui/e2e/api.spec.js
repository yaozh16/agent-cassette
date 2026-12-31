// 真实核心和 BFF 的查询、隔离与深链接契约回归。
import { test, expect } from '@playwright/test';
import { startRuntime, script } from './runtime';
let runtime;
test.beforeAll(async () => {
  runtime = await startRuntime();
});
test.afterAll(async () => {
  await runtime?.stop();
});
test('asset and session queries preserve group ownership', async ({ request }) => {
  const api = runtime.base + '/api/internal';
  expect((await request.post(api + '/scripts', { data: script })).status()).toBe(201);
  expect((await request.post(api + '/groups', { data: { id: 'isolated' } })).ok()).toBeTruthy();
  const response = await request.get(api + '/scripts/navigation-tape');
  const global = await response.json();
  global.nodes[0].response.chunks[0].delta = 'changed';
  expect(
    (
      await request.put(api + '/scripts/navigation-tape', {
        data: global,
        headers: { 'If-Match': response.headers().etag },
      })
    ).ok(),
  ).toBeTruthy();
  expect(
    (await (await request.get(api + '/groups/isolated/scripts/navigation-tape')).json()).nodes[0].response
      .chunks[0].delta,
  ).toBe('original-response');
  expect((await request.get(api + '/groups/absent/scripts/navigation-tape')).status()).toBe(404);
  const sessions = await (await request.get(api + '/sessions')).json();
  expect(sessions.items.find((s) => s.session_id === 'navigation-session').assets).toEqual([
    'navigation-tape',
  ]);
  expect((await (await request.get(api + '/sessions?group=isolated')).json()).items).toEqual([]);
  expect((await request.get(api + '/groups/default/scripts')).status()).toBe(200);
  for (const route of [
    '/groups/isolated/scripts/navigation-tape',
    '/observe/sessions/navigation-session',
    '/settings/capture',
    '/upstreams/new',
  ])
    expect((await request.get(runtime.base + route)).status()).toBe(200);
  expect((await request.get(runtime.base + '/missing.js')).status()).toBe(404);
  expect((await request.get(runtime.base + '/unknown')).status()).toBe(404);
  // 真正回放通过组内资产输出，事件查询据实际 group/session 关联。
  const replay = await request.post(runtime.core + '/groups/isolated/replay/v1/chat/completions', {
    data: { model: 'test-model', messages: [{ role: 'user', content: 'navigation' }], stream: true },
  });
  expect(replay.ok()).toBeTruthy();
  expect(await replay.text()).toContain('original-response');
  await expect
    .poll(async () => (await (await request.get(api + '/telemetry?group=isolated&limit=1')).json()).length)
    .toBe(1);
  const events = await (await request.get(api + '/telemetry?group=isolated&limit=1')).json();
  expect(events[0].group).toBe('isolated');
  expect(await (await request.get(api + '/telemetry?group=absent')).json()).toEqual([]);
  // 无关默认组事件晚于目标组事件，筛选仍须先于 limit。
  await request.post(runtime.core + '/mode/replay/v1/chat/completions', {
    data: { model: 'test-model', messages: [{ role: 'user', content: 'navigation' }], stream: true },
  });
  await expect
    .poll(async () => (await (await request.get(api + '/telemetry?limit=1')).json())[0]?.group || 'default')
    .toBe('default');
  expect((await (await request.get(api + '/telemetry?group=isolated&limit=1')).json())[0].group).toBe(
    'isolated',
  );
  const another = structuredClone(script);
  another.meta.id = 'second-asset';
  expect((await request.post(api + '/scripts', { data: another })).ok()).toBeTruthy();
  expect((await request.get(api + '/groups/isolated/scripts/second-asset')).status()).toBe(404);
  const combined = await (await request.get(api + '/sessions?q=navigation-session')).json();
  expect(combined.items).toHaveLength(1);
  expect(combined.items[0].assets).toEqual(['navigation-tape', 'second-asset']);
  const policy = await (await request.get(api + '/policy')).json();
  policy.seed = 91;
  expect((await request.put(api + '/policy', { data: policy })).ok()).toBeTruthy();
  const modes = (await (await request.get(api + '/groups')).json()).find(
    (group) => group.id === 'default',
  ).mode_enable;
  expect(
    (
      await request.put(api + '/groups/default/modes', { data: { mode_enable: { ...modes, record: false } } })
    ).ok(),
  ).toBeTruthy();
  await runtime.restartCore();
  expect((await (await request.get(api + '/policy')).json()).seed).toBe(91);
  const restoredModes = (await (await request.get(api + '/groups')).json()).find(group => group.id === 'default').mode_enable;
  expect(restoredModes).toEqual({ ...modes, record: false });
  const recordRequest = { model: 'test-model', messages: [{ role: 'user', content: 'navigation' }] };
  expect((await request.post(runtime.core + '/mode/record/v1/chat/completions', { data: recordRequest })).status()).toBe(404);
  expect((await request.put(api + '/groups/default/modes', { data: { mode_enable: modes } })).ok()).toBeTruthy();
  await runtime.restartCore();
  expect((await (await request.get(api + '/groups')).json()).find(group => group.id === 'default').mode_enable).toEqual(modes);
  const restored = await (await request.get(api + '/sessions?q=navigation-session')).json();
  expect(restored.items[0].assets).toEqual(['navigation-tape', 'second-asset']);
  expect(restored.items[0].recent_event_count).toBe(0);
});
