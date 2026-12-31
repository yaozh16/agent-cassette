// 真实 BFF 托管的生成帮助在同一控制台中导航，支持刷新、章节锚点和历史返回。
import { test, expect } from '@playwright/test';
import { startRuntime } from './runtime';
let runtime;
test.beforeAll(async () => {
  runtime = await startRuntime();
});
test.afterAll(async () => {
  await runtime?.stop();
});
test('generated help stays in the workspace across documents and history', async ({
  page,
  request,
}) => {
  const documentRequests = [];
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.match(/^\/help-content\/.*\.json$/))
      documentRequests.push(request.url());
  });
  await page.goto(runtime.base + '/groups');
  const navigation = page.getByRole('navigation', { name: '主导航' });
  await navigation.evaluate((node) => {
    node.dataset.continuity = 'preserved';
  });
  await navigation.getByRole('link', { name: '使用帮助', exact: true }).click();
  await expect(page.locator('#workspace article h1')).toHaveText('使用帮助');
  await expect(navigation).toHaveAttribute('data-continuity', 'preserved');
  await expect(
    navigation.getByRole('link', { name: '使用帮助', exact: true }),
  ).toHaveAttribute('aria-current', 'page');
  await expect(page.getByRole('link', { name: '返回控制台' })).toHaveCount(0);
  await page
    .locator('article')
    .getByRole('link', { name: '开始录制 LLM 请求 →' })
    .click();
  await expect(page).toHaveURL(
    /\/help\/docs\/manual\/guides\/record-replay.zh.html$/,
  );
  await expect(page.locator('article h1')).toBeVisible();
  await expect(navigation).toHaveAttribute('data-continuity', 'preserved');
  const contents = page.getByRole('navigation', { name: '帮助目录' });
  const anchor = contents.locator('a[href^="#"]').first();
  const hash = await anchor.getAttribute('href');
  await anchor.click();
  await expect
    .poll(() => decodeURIComponent(new URL(page.url()).hash))
    .toBe(hash);
  await page.reload();
  await expect(page.locator('article h1')).toBeAttached();
  await expect(navigation).toBeVisible();
  await expect(
    page.locator('article').locator(`[id="${hash.slice(1)}"]`),
  ).toBeInViewport();
  const breadcrumb = page.getByRole('navigation', { name: '帮助路径' });
  await expect(breadcrumb.locator('[aria-current=page]')).toHaveText(
    await page.locator('article h1').innerText(),
  );
  await expect(contents.locator('a:not([href^="#"])')).toHaveCount(0);
  await breadcrumb.getByRole('link', { name: '使用手册', exact: true }).click();
  await expect(page.locator('article h1')).toHaveText('使用帮助');
  await page.goBack();
  await expect(page).toHaveURL(/record-replay.zh.html#/);
  await expect(page.locator('article h1')).toBeAttached();
  expect(
    (await request.get(runtime.base + '/help-content/index.json')).ok(),
  ).toBeTruthy();
  await page.goto(runtime.base + '/help/missing.html');
  await expect(page.getByRole('alert')).toContainText('帮助文档不存在');
  expect(documentRequests).toEqual([]);
  await expect(navigation).toBeVisible();
});
