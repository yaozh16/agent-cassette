// 将项目 Markdown 文档及其引用资源生成工作区使用的静态帮助内容。
import { readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import MarkdownIt from 'markdown-it';
import GithubSlugger from 'github-slugger';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const home = 'docs/manual/README.md';
const escape = (text) => String(text).replace(/[&<>"']/g, (char) => ({
  '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
}[char]));
const outputPath = (file) => `help-content/${file.replace(/\.md$/i, '.json')}`;

export class HelpSite {
  constructor() {
    this.files = new Map();
    this.pending = new Set([home]);
    this.markdown = new MarkdownIt({ html: true });
  }

  async build() {
    // 沿正文链接收集文档和图片，使发布产物不依赖源码目录。
    for (const file of this.pending) {
      const source = await readFile(path.join(root, file));
      if (/\.md$/i.test(file)) {
        const html = await this.render(source.toString(), file);
        this.files.set(outputPath(file), html);
        if (file === home) this.files.set('help-content/index.json', html);
      } else {
        this.files.set(outputPath(file), source);
      }
    }
    return this.files;
  }

  async reference(href, file) {
    if (/^(?:[a-z][a-z\d+.-]*:|\/\/|#|\/)/i.test(href)) return href;
    const [, pathname, suffix] = href.match(/^([^?#]*)(.*)$/);
    let target = path.posix.normalize(path.posix.join(path.posix.dirname(file), decodeURIComponent(pathname)));
    const info = await stat(path.join(root, target));
    if (info.isDirectory()) target = path.posix.join(target, 'README.md');
    this.pending.add(target);
    const destination = /\.md$/i.test(target) ? `help/${target.replace(/\.md$/i, '.html')}` : outputPath(target);
    return `/${destination.split('/').map(encodeURIComponent).join('/')}${suffix}`;
  }

  tableOfContents(headings) {
    const root = { level: 1, children: [] };
    const parents = [root];
    // 按标题层级归入最近的上级，跳级标题也保留实际的父子关系。
    for (const heading of headings) {
      const level = Number(heading.level.slice(1));
      if (level === 1) continue;
      while (parents.at(-1).level >= level) parents.pop();
      const node = { ...heading, level, children: [] };
      parents.at(-1).children.push(node);
      parents.push(node);
    }
    const render = (nodes) => `<ul>${nodes.map(({ title, id, children }) =>
      `<li><a href="#${escape(id)}">${escape(title)}</a>${children.length ? render(children) : ''}</li>`).join('')}</ul>`;
    return render(root.children);
  }

  async render(source, file) {
    const tokens = this.markdown.parse(source, {});
    const slugger = new GithubSlugger();
    const headings = [];
    // 标题使用 GitHub 风格锚点，正文仍可在仓库内直接阅读。
    for (let i = 0; i < tokens.length; i += 1) {
      if (tokens[i].type !== 'heading_open') continue;
      const title = tokens[i + 1].children
        .filter((token) => ['text', 'code_inline', 'image'].includes(token.type))
        .map((token) => token.content).join('');
      const id = slugger.slug(title);
      tokens[i].attrSet('id', id);
      headings.push({ title, id, level: tokens[i].tag });
    }
    let body = this.markdown.renderer.render(tokens, this.markdown.options, {});
    // 同时处理 Markdown 链接和文档中原生 HTML 的图片引用。
    const references = [...body.matchAll(/\b(href|src)="([^"]*)"/g)];
    for (const match of references.reverse()) {
      const url = match[2].replaceAll('&amp;', '&');
      const value = await this.reference(url, file);
      body = body.slice(0, match.index) + `${match[1]}="${escape(value)}"` + body.slice(match.index + match[0].length);
    }
    const title = headings[0]?.title || '使用帮助';
    const toc = this.tableOfContents(headings);
    return JSON.stringify({ title, body, toc });
  }
}
