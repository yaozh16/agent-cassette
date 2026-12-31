// 真实使用流程：资产入库、组隔离、候选配置、回放与观测导航。
import { test, expect } from '@playwright/test';
import { startRuntime, script } from './runtime';
let runtime;
test.beforeAll(async () => {
  runtime = await startRuntime();
});
test.afterAll(async () => {
  await runtime?.stop();
});
test.beforeEach(async ({ request }, info) => {
  if (info.title.startsWith('group workflow')) return;
  const api = runtime.base + '/api/internal';
  if (!(await request.get(api + '/scripts/navigation-tape')).ok())
    await request.post(api + '/scripts', { data: script });
  if (!(await request.get(api + '/groups/cohort-a/policy')).ok())
    await request.post(api + '/groups', { data: { id: 'cohort-a' } });
});
test('group workflow preserves actual copies and saved candidate scope', async ({
  page,
  request,
}) => {
  const api = runtime.base + '/api/internal';
  expect(
    (await request.post(api + '/scripts', { data: script })).ok(),
  ).toBeTruthy();
  await page.goto(runtime.base + '/groups');
  await page.getByPlaceholder('组 id（留空自动生成）').fill('cohort-a');
  await page.getByRole('button', { name: '创建服务组', exact: true }).click();
  await expect(page).toHaveURL(/groups\/cohort-a\/record/);
  await page.getByRole('link', { name: '剧本集', exact: true }).click();
  await expect(
    page.getByRole('link', { name: 'navigation-tape', exact: true }),
  ).toBeVisible();
  await page.getByRole('link', { name: '选择剧本并回放', exact: true }).click();
  await page.getByLabel('全部组内剧本', { exact: true }).uncheck();
  await page.getByLabel('navigation-tape', { exact: true }).check();
  await page.getByRole('button', { name: '保存候选集' }).click();
  await expect(page.getByRole('status')).toHaveText('候选范围已保存');
  await page.reload();
  await expect(
    page.getByLabel('navigation-tape', { exact: true }),
  ).toBeChecked();
  const detail = await request.get(api + '/scripts/navigation-tape');
  const edited = await detail.json();
  edited.nodes[0].response.chunks[0].delta = 'changed-global';
  expect(
    (
      await request.put(api + '/scripts/navigation-tape', {
        headers: { 'If-Match': detail.headers().etag },
        data: edited,
      })
    ).ok(),
  ).toBeTruthy();
  const copy = await (
    await request.get(api + '/groups/cohort-a/scripts/navigation-tape')
  ).json();
  expect(copy.nodes[0].response.chunks[0].delta).toBe('original-response');
  await page.getByRole('link', { name: '查看组内剧本', exact: true }).click();
  await page
    .getByRole('link', { name: 'navigation-tape', exact: true })
    .click();
  await expect(page.getByRole('button', { name: '编辑 JSON' })).toHaveCount(0);
  await expect(
    page.getByText('original-response', { exact: false }).first(),
  ).toBeVisible();
  await page.reload();
  await expect(
    page.getByRole('heading', { name: '服务组 / cohort-a / 剧本集 / navigation-tape' }),
  ).toBeVisible();
});
test('session source, legacy redirects and narrow screen navigation', async ({
  page,
  request,
}) => {
  const sessions = await (
    await request.get(
      runtime.base + '/api/internal/sessions?q=navigation-session',
    )
  ).json();
  expect(sessions.items[0].assets).toContain('navigation-tape');
  expect(sessions.items[0].recent_groups).toEqual([]);
  await page.goto(runtime.base + '/profile?session=navigation-session');
  await expect(page).toHaveURL(/observe\/sessions\/navigation-session/);
  await expect(
    page.getByRole('radio', { name: 'navigation-tape', exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'LLM 逐轮明细', exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: '执行时间线（三泳道）', exact: true }),
  ).toHaveCount(0);
  await page.getByRole('button', { name: '行为轨迹', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: '执行时间线（三泳道）', exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: '从 AcTrail 捕获', exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'LLM 逐轮明细', exact: true }),
  ).toHaveCount(0);
  await page.getByRole('button', { name: '请求与事件', exact: true }).click();
  await expect(page.getByText('暂无符合条件的事件。')).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(runtime.base + '/groups/default/config');
  await expect(page.getByRole('button', { name: '保存策略' })).toBeEnabled();
  await page.goto(runtime.base + '/telemetry');
  await expect(page).toHaveURL(/observe\?tab=events/);
});
test('unsaved group changes guard navigation and preserve saved policy', async ({
  page,
}) => {
  await page.goto(runtime.base + '/groups/cohort-a/config');
  await expect(page.getByRole('button', { name: '保存策略' })).toBeEnabled();
  const number = page.locator('input[type=number]').first();
  await number.fill('73');
  page.once('dialog', (dialog) => dialog.dismiss());
  await page.getByRole('link', { name: '剧本集', exact: true }).click();
  await expect(page).toHaveURL(/cohort-a\/config/);
  await page.getByRole('button', { name: '保存策略' }).click();
  await expect(page.getByRole('status')).toHaveText('运行策略已保存');
  await page.getByRole('link', { name: '剧本集', exact: true }).click();
  await page.goBack();
  await expect(page.locator('input[type=number]').first()).toHaveValue('73');
});
test('record preparation publishes a shared target plan and links to replay selection', async ({
  page,
  request,
}) => {
  await page.goto(
    runtime.base + '/groups/cohort-a/record?session=future-recording',
  );
  await expect(
    page.getByRole('heading', { name: '服务组 / cohort-a' }),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Ready：发布完整计划' }).click();
  await expect
    .poll(
      async () =>
        (
          await (
            await request.get(
              runtime.base + '/api/internal/scripts/future-recording/hook-plan',
            )
          ).json()
        ).entries.length,
    )
    .toBe(1);
  await page.getByRole('button', { name: '清空计划', exact: true }).click();
  await expect
    .poll(
      async () =>
        (
          await (
            await request.get(
              runtime.base + '/api/internal/scripts/future-recording/hook-plan',
            )
          ).json()
        ).entries.length,
    )
    .toBe(0);
  await page.goto(runtime.base + '/scripts/navigation-tape');
  await page.getByRole('button', { name: '用于回放', exact: true }).click();
  await page
    .getByRole('group', { name: '目标组', exact: true })
    .getByRole('radio', { name: 'cohort-a', exact: true })
    .check();
  await page.getByRole('button', { name: '仅使用此组内副本并接入' }).click();
  await expect(page).toHaveURL(/groups\/cohort-a\/replay/);
  await expect(
    page.getByRole('checkbox', { name: 'navigation-tape', exact: true }),
  ).toBeChecked();
});

test('mobile menu supports keyboard dismissal and closes after navigation', async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto(runtime.base + '/groups');
  const menu = page.getByRole('button', { name: '菜单', exact: true });
  const navigation = page.getByRole('navigation', { name: '主导航' });
  await expect(navigation).toBeHidden();
  await menu.click();
  await expect(navigation).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(navigation).toBeHidden();
  await expect(menu).toBeFocused();
  await menu.click();
  await navigation.getByRole('link', { name: '运行观测', exact: true }).click();
  await expect(page).toHaveURL(/\/observe$/);
  await expect(navigation).toBeHidden();
  await page.setViewportSize({ width: 1440, height: 1000 });
  await expect(navigation).toBeVisible();
});

test('read-only group navigation and reverted hook edits do not warn on leave', async ({
  page,
}) => {
  const dialogs = [];
  page.on('dialog', async (dialog) => {
    dialogs.push(dialog.message());
    await dialog.dismiss();
  });
  await page.goto(runtime.base + '/groups/cohort-a/overview');
  await expect(page).toHaveURL(/cohort-a\/record$/);
  await page.getByRole('navigation', {name: '页面路径'}).getByRole('link', { name: '服务组', exact: true }).click();
  await expect(page).toHaveURL(/\/groups$/);
  await page.getByRole('link', { name: 'cohort-a', exact: true }).click();
  await expect(page).toHaveURL(/cohort-a\/record$/);
  await page.getByRole('link', { name: '运行配置', exact: true }).click();
  await page.getByRole('link', { name: '录制', exact: true }).click();
  await page.goto(runtime.base + '/groups/cohort-a/record?session=clean-hook');
  await expect(page.getByText('加载中…', { exact: true })).toHaveCount(0);
  const steps = page.getByLabel('发布后第 N 次请求', { exact: true });
  await steps.fill('2');
  await steps.fill('1');
  await page.getByRole('link', { name: '回放', exact: true }).click();
  await expect(page).toHaveURL(/cohort-a\/replay$/);
  expect(dialogs).toEqual([]);
});

test('connection guide toggles keep the heading at the same viewport position', async ({
  page,
}) => {
  for (const width of [375, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto(runtime.base + '/groups/cohort-a/replay');
    const toggle = page.getByRole('button', { name: /生成接入命令/ });
    await expect(page.getByRole('button', { name: '复制命令' })).toHaveCount(2);
    await toggle.evaluate((element) =>
      window.scrollTo(
        0,
        window.scrollY + element.getBoundingClientRect().top - 180,
      ),
    );
    const initial = await toggle.boundingBox();
    for (const open of [false, true, false, true]) {
      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-expanded', String(open));
      await expect
        .poll(async () => Math.abs((await toggle.boundingBox()).y - initial.y))
        .toBeLessThan(2);
    }
    await toggle.click();
    await page.evaluate(() => window.scrollTo(0, 0));
    await expect.poll(async () => page.evaluate(() => window.scrollY)).toBe(0);
    await expect(toggle).toBeVisible();
  }
});

test('task entry opens access and prepares replay without leaving the workflow', async ({
  page,
  request,
}) => {
  const api = runtime.base + '/api/internal';
  const modes = (await (await request.get(api + '/groups')).json()).find(
    (group) => group.id === 'cohort-a',
  ).mode_enable;
  await request.put(api + '/groups/cohort-a/modes', {
    data: { mode_enable: { ...modes, replay: false } },
  });
  await page.goto(runtime.base + '/groups/cohort-a/overview');
  await expect(page).toHaveURL(/cohort-a\/record$/);
  await page.getByRole('link', { name: '回放', exact: true }).click();
  await expect(page).toHaveURL(/cohort-a\/replay$/);
  await expect(page.getByRole('button', { name: '复制命令' })).toHaveCount(0);
  await page.getByRole('button', { name: '开放接入', exact: true }).click();
  await expect(page.getByRole('button', { name: '复制命令' })).toHaveCount(2);
  await page
    .getByRole('link', { name: '匹配与未命中处理', exact: true })
    .click();
  await expect(
    page.getByRole('radio', { name: '返回错误', exact: true }),
  ).toBeVisible();
  await page.getByRole('link', { name: '← 返回回放', exact: true }).click();
  await expect(page.getByRole('button', { name: '复制命令' })).toHaveCount(2);
  await page.getByRole('link', { name: '系统设置', exact: true }).click();
  await page.getByRole('link', { name: '采集', exact: true }).click();
  const capture = page.getByRole('switch', { name: 'AcTrail 同步抓取' });
  const wasEnabled = await capture.isChecked();
  await capture.click();
  await expect
    .poll(
      async () =>
        (await (await request.get(api + '/actrail-preference')).json()).enabled,
    )
    .toBe(!wasEnabled);
  await page.reload();
  await expect(capture).toBeChecked({ checked: !wasEnabled });
});
