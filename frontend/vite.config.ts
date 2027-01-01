import { resolve } from 'node:path'
import { defineConfig, loadEnv, type Plugin } from 'vite'
import tailwindcss from '@tailwindcss/vite'
import { isReadOnlyApiRequestAllowed } from './vite.read-only'

export default defineConfig(({ mode }) => {
  const rootEnv = loadEnv(mode, resolve(process.cwd(), '..'), '')
  const frontendEnv = loadEnv(mode, process.cwd(), '')
  const env = {
    ...rootEnv,
    ...frontendEnv,
    ...process.env,
  }

  const backendPort = env.BACKEND_PORT || '3001'
  const publicPort = Number.parseInt(env.DEBUG_PORT || env.VITE_DEV_PORT || '5173', 10)
  const apiTarget = env.VITE_API_TARGET || `http://127.0.0.1:${backendPort}`
  const skinsTarget = env.VITE_API_TARGET || `https://svocraft.xyz`
  const readOnlyApi = env.VITE_API_READ_ONLY === 'true'

  const readOnlyGuard: Plugin = {
    name: 'read-only-api-guard',
    configureServer(server) {
      if (!readOnlyApi) return
      server.middlewares.use('/api', (req, res, next) => {
        if (isReadOnlyApiRequestAllowed(req.method, req.url)) {
          next()
          return
        }
        res.statusCode = 405
        res.setHeader('Content-Type', 'application/json; charset=utf-8')
        res.setHeader('Cache-Control', 'no-store')
        res.setHeader('Allow', 'GET, HEAD')
        res.end(JSON.stringify({ error: 'Read-only mode: request blocked' }))
      })
    },
    configurePreviewServer(server) {
      if (!readOnlyApi) return
      server.middlewares.use('/api', (req, res, next) => {
        if (isReadOnlyApiRequestAllowed(req.method, req.url)) {
          next()
          return
        }
        res.statusCode = 405
        res.setHeader('Content-Type', 'application/json; charset=utf-8')
        res.setHeader('Cache-Control', 'no-store')
        res.setHeader('Allow', 'GET, HEAD')
        res.end(JSON.stringify({ error: 'Read-only mode: request blocked' }))
      })
    },
  }

  const apiProxy = {
    '/api/skins': {
      target: skinsTarget,
      changeOrigin: true
    },
    '/api': {
      target: apiTarget,
      changeOrigin: true,
      ws: !readOnlyApi,
    }
  }

  return {
    plugins: [tailwindcss(), readOnlyGuard],
    build: {
      rollupOptions: {
        output: {
          manualChunks(id) {
            if (id.includes('node_modules/three')) {
              return 'three-vendor'
            }

            if (id.includes('node_modules/skinview3d')) {
              return 'skinviewer'
            }

            if (id.includes('node_modules/react-hot-toast')) {
              return 'feedback-vendor'
            }

            if (id.includes('node_modules/react') || id.includes('node_modules/react-dom')) {
              return 'react-vendor'
            }

            return undefined
          },
        },
      },
    },
    server: {
      host: '0.0.0.0',
      port: publicPort,
      proxy: apiProxy,
    },
    preview: {
      host: '0.0.0.0',
      port: 4173,
      proxy: apiProxy,
    },
  }
})
