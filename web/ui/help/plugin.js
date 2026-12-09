// 在构建时输出静态帮助文件，并为 Vite 开发服务提供相同页面。
import { HelpSite } from './site.js';

export default function helpPlugin() {
  return {
    name: 'agent-cassette-help',
    async generateBundle() {
      for (const [fileName, source] of await new HelpSite().build()) {
        this.emitFile({ type: 'asset', fileName, source });
      }
    },
    configureServer(server) {
      server.middlewares.use(async (request, response, next) => {
        const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
        if (pathname !== '/help' && !pathname.startsWith('/help/')) return next();
        try {
          const files = await new HelpSite().build();
          const key = pathname === '/help' || pathname === '/help/' ? 'help/index.html' : pathname.slice(1);
          const content = files.get(key);
          if (content === undefined) {
            response.statusCode = 404;
            return response.end('Help page not found');
          }
          const extension = key.split('.').pop();
          const types = { html: 'text/html; charset=utf-8', css: 'text/css', svg: 'image/svg+xml', png: 'image/png' };
          response.setHeader('Content-Type', types[extension] || 'application/octet-stream');
          response.end(content);
        } catch (error) {
          next(error);
        }
      });
    },
  };
}
