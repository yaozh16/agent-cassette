// 在构建时输出静态帮助文件，并为 Vite 开发服务提供相同内容。
import { HelpSite } from './site.js';

export default function helpPlugin() {
  return {
    name: 'agent-cassette-help',
    resolveId(id) {
      if (id === 'virtual:help-documents') return '\0virtual:help-documents';
    },
    async load(id) {
      if (id !== '\0virtual:help-documents') return;
      const files = await new HelpSite().build();
      const documents = Object.fromEntries(
        [...files].filter(([name]) => name.endsWith('.json'))
          .map(([name, content]) => [`/${name}`, JSON.parse(content)]),
      );
      return `export default ${JSON.stringify(documents)}`;
    },
    handleHotUpdate({ file, server }) {
      if (!file.endsWith('.md')) return;
      const module = server.moduleGraph.getModuleById('\0virtual:help-documents');
      if (module) {
        server.moduleGraph.invalidateModule(module);
        server.ws.send({ type: 'full-reload' });
      }
    },
    async generateBundle() {
      for (const [fileName, source] of await new HelpSite().build()) {
        this.emitFile({ type: 'asset', fileName, source });
      }
    },
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
        if (pathname === '/help' || pathname === '/help/' || (pathname.startsWith('/help/') && pathname.endsWith('.html'))) {
          request.url = '/index.html';
          return next();
        }
        if (!pathname.startsWith('/help-content/')) return next();
        try {
          const files = await new HelpSite().build();
          const key = pathname.slice(1);
          const content = files.get(key);
          if (content === undefined) {
            response.statusCode = 404;
            return response.end('Help page not found');
          }
          const extension = key.split('.').pop();
          const types = { json: 'application/json; charset=utf-8', css: 'text/css', svg: 'image/svg+xml', png: 'image/png' };
          response.setHeader('Content-Type', types[extension] || 'application/octet-stream');
          response.end(content);
        } catch (error) {
          next(error);
        }
      });
    },
  };
}
