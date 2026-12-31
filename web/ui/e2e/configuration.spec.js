// 真实控制面流程：策略持久化、禁用后保留参数，以及 MCP 绑定与录制资产查询。
import { test, expect } from '@playwright/test';
import { startRuntime, script } from './runtime';
let runtime;
test.beforeAll(async () => {
  runtime = await startRuntime({ matcherSelect: 'first' });
});
test.afterAll(async () => {
  await runtime?.stop();
});
test('policy choices and module switches preserve saved values', async ({
  page,
  request,
}) => {
  const api = runtime.base + '/api/internal';
  await request.post(api + '/groups', { data: { id: 'policy-ui' } });
  await page.goto(runtime.base + '/groups/policy-ui/config?policy=matching');
  await expect(
    page.getByRole('radio', { name: '最早录制', exact: true }),
  ).toBeChecked();
  await page.getByRole('radio', { name: '按权重随机', exact: true }).check();
  await page
    .getByRole('button', { name: '按权重随机说明', exact: true })
    .click();
  await expect(
    page.getByRole('note').filter({ hasText: '按节点权重' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(
    page.getByRole('note').filter({ hasText: '按节点权重' }),
  ).toBeHidden();
  await page.getByRole('button', { name: '保存策略', exact: true }).click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/groups/policy-ui/policy')).json())
          .matcher_select,
    )
    .toBe('weighted');
  await page.getByRole('radio', { name: '真实转发', exact: true }).check();
  await page.getByRole('button', { name: '保存策略', exact: true }).click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/groups/policy-ui/policy')).json())
          .fallback.on_miss,
    )
    .toBe('forward');
  await page.reload();
  await expect(
    page.getByRole('radio', { name: '真实转发', exact: true }),
  ).toBeChecked();
  await page.getByRole('button', { name: '故障注入', exact: true }).click();
  const toggle = page.getByRole('switch', { name: '故障注入启用' });
  const delay = page.getByLabel('长尾附加延迟（毫秒）', { exact: true });
  await expect(delay).toBeDisabled();
  await expect(page.getByLabel('独立错误响应', { exact: true })).toBeEnabled();
  await toggle.check();
  await delay.fill('27');
  await toggle.uncheck();
  await page.getByRole('button', { name: '保存策略', exact: true }).click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/groups/policy-ui/policy')).json())
          .fault.heavy_tail_ms,
    )
    .toBe(27);
  await page.reload();
  await expect(delay).toBeDisabled();
  await toggle.check();
  await expect(delay).toHaveValue('27');
});
test('tool resources bind a session and inspect ingested MCP recordings', async ({
  page,
  request,
}) => {
  await page.goto(runtime.base + '/upstreams?kind=tools');
  await page.getByLabel('Session', { exact: true }).fill('ui-tools');
  await page
    .getByLabel('上游 URL', { exact: true })
    .fill(runtime.core + '/mcp/replay/sessions/ui-tools/mcp');
  await page.getByRole('button', { name: '保存绑定' }).click();
  await expect(page.getByRole('status')).toBeVisible();
  await page.reload();
  await page.getByLabel('Session', { exact: true }).fill('ui-tools');
  await page.getByRole('button', { name: '读取绑定' }).click();
  await expect(page.getByLabel('上游 URL', { exact: true })).toHaveValue(
    runtime.core + '/mcp/replay/sessions/ui-tools/mcp',
  );
  // 帧上报是产品的正式录制入口，调用真实配对、存储和查询链路。
  const reply = await request.post(
    runtime.base + '/api/internal/mcp/sessions/ui-tools/frames',
    {
      data: {
        frames: [
          {
            direction: 'c2s',
            line: JSON.stringify({
              jsonrpc: '2.0',
              id: 1,
              method: 'tools/list',
              params: {},
            }),
            observed_at_us: 1000,
          },
          {
            direction: 's2c',
            line: JSON.stringify({
              jsonrpc: '2.0',
              id: 1,
              result: { tools: [] },
            }),
            observed_at_us: 2000,
          },
        ],
      },
    },
  );
  expect(reply.ok()).toBeTruthy();
  await page.getByRole('link', { name: '查看此 Session 的工具剧本' }).click();
  await page.getByRole('button', { name: '查询工具剧本' }).click();
  await expect(
    page.getByRole('region', { name: '工具剧本结果' }),
  ).toBeVisible();
  await page.getByText('查看录制数据', { exact: true }).click();
  await expect(page.locator('pre')).toContainText('tools/list');
  const replay = await request.post(
    runtime.base + '/api/internal/mcp/sessions/ui-tools/call',
    {
      data: {
        request_raw: JSON.stringify({
          jsonrpc: '2.0',
          id: 2,
          method: 'tools/list',
          params: {},
        }),
      },
    },
  );
  expect(replay.ok()).toBeTruthy();
  expect(JSON.parse((await replay.json()).response_raw).result.tools).toEqual(
    [],
  );
});

test('tool library requests directory capability separately from asset lookup', async ({
  page,
}) => {
  for (const [protocol, endpoint] of [
    ['mcp', '/internal/mcp/sessions'],
    ['e2b', '/internal/tool/traces'],
  ]) {
    const response = page.waitForResponse((reply) =>
      reply.url().endsWith('/api' + endpoint),
    );
    await page.goto(runtime.base + '/scripts?kind=tools&protocol=' + protocol);
    expect((await response).ok()).toBeTruthy();
    await expect(
      page.getByRole('region', { name: '工具剧本结果' }),
    ).toContainText('暂不支持全量查看，仅支持检索');
    await expect(
      page.getByRole('button', { name: '查询工具剧本' }),
    ).toBeDisabled();
    await page
      .getByRole('textbox')
      .fill(
        protocol === 'mcp'
          ? 'ui-tools'
          : '11111111-1111-1111-1111-111111111111',
      );
    await expect(
      page.getByRole('button', { name: '查询工具剧本' }),
    ).toBeEnabled();
  }
});

test('default routing and group endpoint permissions remain independent', async ({
  page,
  request,
}) => {
  const api = runtime.base + '/api/internal';
  await request.post(api + '/groups', { data: { id: 'endpoint-ui' } });
  const original = await (
    await request.get(api + '/groups/endpoint-ui/policy')
  ).json();
  await page.goto(runtime.base + '/groups/endpoint-ui/config');
  await expect(
    page.getByRole('radio', { name: '剧本回放', exact: true }),
  ).toHaveCount(0);
  await page.getByLabel('随机种子', { exact: true }).fill('91');
  await page.getByRole('button', { name: '保存策略', exact: true }).click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/groups/endpoint-ui/policy')).json())
          .seed,
    )
    .toBe(91);
  expect(
    (await (await request.get(api + '/groups/endpoint-ui/policy')).json()).mode,
  ).toBe(original.mode);
  await page.getByRole('checkbox', { name: '剧本回放', exact: true }).uncheck();
  await page.getByRole('button', { name: '保存接入方式', exact: true }).click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/groups')).json()).find(
          (group) => group.id === 'endpoint-ui',
        ).mode_enable.replay,
    )
    .toBe(false);
  expect(
    (
      await request.post(
        runtime.core + '/groups/endpoint-ui/replay/v1/chat/completions',
        { data: { model: 'test', messages: [] } },
      )
    ).status(),
  ).toBe(404);
  await page.goto(runtime.base + '/groups/default/config');
  await page.getByRole('radio', { name: '真实转发', exact: true }).check();
  await page.getByRole('button', { name: '保存策略', exact: true }).click();
  await expect
    .poll(async () => (await (await request.get(api + '/policy')).json()).mode)
    .toBe('forward');
  await page.reload();
  await expect(
    page.getByRole('radio', { name: '真实转发', exact: true }),
  ).toBeChecked();
  await expect(
    page.getByRole('checkbox', { name: '剧本回放', exact: true }),
  ).toBeChecked();
});

test('timing branches preserve parameters and use the selected replay shaper', async ({
  page,
  request,
}) => {
  const api = runtime.base + '/api/internal';
  await request.post(api + '/scripts', { data: script });
  await page.goto(runtime.base + '/groups/default/config?policy=timing');
  const first = page.getByLabel('首包延迟（毫秒）', { exact: true });
  const between = page.getByLabel('包间延迟（毫秒）', { exact: true });
  const save = page.getByRole('button', { name: '保存策略', exact: true });
  const replay = async () => {
    const start = performance.now();
    const response = await request.post(
      runtime.core + '/mode/replay/v1/chat/completions',
      {
        data: {
          model: 'test-model',
          messages: [{ role: 'user', content: 'navigation' }],
          stream: true,
        },
      },
    );
    expect(response.ok()).toBeTruthy();
    expect(await response.text()).toContain('original-response');
    return performance.now() - start;
  };
  await expect(first).toHaveValue('1');
  await expect(page.getByLabel('并发阈值', { exact: true })).toHaveCount(0);
  await first.fill('80');
  await between.fill('12');
  await save.click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/policy')).json()).shaping.direct
          .ttft_ms,
    )
    .toBe(80);
  expect(await replay()).toBeGreaterThanOrEqual(60);

  await page.getByRole('radio', { name: '容量模型', exact: true }).check();
  await expect(first).toHaveCount(1);
  await expect(first).toHaveValue('600');
  await expect(between).toHaveValue('17');
  await expect(page.getByLabel('并发阈值', { exact: true })).toBeVisible();
  await save.click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/policy')).json()).shaping.mode,
    )
    .toBe('model');
  expect((await (await request.get(api + '/policy')).json()).model).toBeNull();
  expect(await replay()).toBeGreaterThanOrEqual(500);

  await first.fill('220');
  await between.fill('23');
  await page.getByRole('radio', { name: '录制时序', exact: true }).check();
  await expect(first).toHaveCount(0);
  await expect(page.getByLabel('并发阈值', { exact: true })).toHaveCount(0);
  await save.click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/policy')).json()).shaping.mode,
    )
    .toBe('recorded');
  await replay();
  await page.reload();
  await page.getByRole('radio', { name: '固定延迟', exact: true }).check();
  await expect(first).toHaveValue('80');
  await expect(between).toHaveValue('12');
  await page.getByRole('radio', { name: '容量模型', exact: true }).check();
  await expect(first).toHaveValue('220');
  await expect(between).toHaveValue('23');
  await save.click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/policy')).json()).shaping.mode,
    )
    .toBe('model');
  expect(await replay()).toBeGreaterThanOrEqual(200);
});
