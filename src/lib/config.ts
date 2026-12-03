import { load, type Store } from '@tauri-apps/plugin-store'

export const WIDGET_TYPES = ['clock', 'countdown', 'sysinfo', 'http', 'rss', 'ping', 'database', 'server'] as const
export type WidgetType = (typeof WIDGET_TYPES)[number]

export interface WindowGeometry {
  x: number
  y: number
  width: number
  height: number
}

export interface WidgetConfig {
  id: string
  type: WidgetType
  enabled: boolean
  options: Record<string, unknown>
  window?: WindowGeometry
}

export interface AppConfig {
  locked: boolean
  opacity: number
  widgets: WidgetConfig[]
  firstRun?: boolean
}

/** 每种挂件的默认逻辑尺寸（不含窗口边框，单位 px）。 */
export const WIDGET_SIZES: Record<WidgetType, { width: number; height: number }> = {
  clock: { width: 230, height: 110 },
  countdown: { width: 260, height: 140 },
  sysinfo: { width: 260, height: 190 },
  http: { width: 300, height: 170 },
  rss: { width: 320, height: 260 },
  ping: { width: 280, height: 150 },
  database: { width: 520, height: 320 },
  server: { width: 440, height: 300 },
}

export function nextNewYear(): string {
  const now = new Date()
  return new Date(now.getFullYear() + 1, 0, 1, 0, 0, 0).toISOString()
}

export function defaultOptions(type: WidgetType): Record<string, unknown> {
  switch (type) {
    case 'clock':
      return { showSeconds: true, showDate: true }
    case 'countdown':
      return { label: '新年', target: nextNewYear() }
    case 'sysinfo':
      return { showNet: true, showSwap: false }
    case 'http':
      return {
        title: 'GitHub',
        url: 'https://api.github.com/repos/tauri-apps/tauri',
        method: 'GET',
        headers: '',
        body: '',
        interval: 120,
        fields: [
          { label: 'Stars', path: 'stargazers_count' },
          { label: 'Forks', path: 'forks_count' },
        ],
      }
    case 'rss':
      return {
        title: '少数派',
        url: 'https://sspai.com/feed',
        limit: 5,
        interval: 600,
      }
    case 'ping':
      return {
        label: '阿里 DNS',
        host: '223.5.5.5',
        port: 443,
        interval: 10,
        timeoutMs: 3000,
      }
    case 'database':
      return {
        title: 'PostgreSQL',
        driver: 'postgres',
        host: '192.168.31.80',
        port: 5432,
        database: 'lirn',
        username: 'lirn',
        query: 'select current_database() as db, current_user as usr, now() as now',
        limit: 10,
        interval: 60,
      }
    case 'server':
      return {
        title: '服务器',
        mode: 'http',
        url: 'https://www.limy.cc',
        expectedStatus: 200,
        timeoutMs: 5000,
        history: 20,
        host: '192.168.31.80',
        port: 22,
        username: 'lirn',
        command: 'uptime; echo ---; free -m | sed -n "1,2p"; echo ---; df -h / | tail -1',
        interval: 30,
      }
  }
}

let seq = 0
export function createWidget(type: WidgetType): WidgetConfig {
  seq += 1
  return {
    id: `${type}-${Date.now().toString(36)}-${seq}`,
    type,
    enabled: true,
    options: defaultOptions(type),
  }
}

export function defaultConfig(): AppConfig {
  const database = createWidget('database')
  database.enabled = false

  return {
    locked: false,
    opacity: 0.82,
    firstRun: true,
    widgets: [
      createWidget('clock'),
      createWidget('sysinfo'),
      createWidget('ping'),
      createWidget('http'),
      createWidget('rss'),
      createWidget('countdown'),
      database,
    ],
  }
}

function isWidgetType(value: unknown): value is WidgetType {
  return WIDGET_TYPES.includes(value as WidgetType)
}

function normalize(raw: Partial<AppConfig> | undefined): AppConfig {
  const fallback = defaultConfig()
  if (!raw) return fallback

  const widgets: WidgetConfig[] = []
  if (Array.isArray(raw.widgets)) {
    for (const item of raw.widgets) {
      if (!item || !isWidgetType(item.type)) continue
      const geometry = normalizeGeometry(item.window)
      widgets.push({
        id: typeof item.id === 'string' && item.id ? item.id : createWidget(item.type).id,
        type: item.type,
        enabled: item.enabled !== false,
        options: { ...defaultOptions(item.type), ...(item.options ?? {}) },
        ...(geometry ? { window: geometry } : {}),
      })
    }
  }

  return {
    locked: raw.locked === true,
    opacity:
      typeof raw.opacity === 'number' && raw.opacity >= 0.2 && raw.opacity <= 1
        ? raw.opacity
        : fallback.opacity,
    firstRun: raw.firstRun !== false,
    widgets: widgets.length ? widgets : fallback.widgets,
  }
}

function normalizeGeometry(raw: WindowGeometry | undefined | null): WindowGeometry | undefined {
  if (!raw) return undefined
  const { x, y, width, height } = raw
  if (![x, y, width, height].every((value) => typeof value === 'number' && Number.isFinite(value))) {
    return undefined
  }
  if (width < 100 || height < 60) return undefined
  return { x, y, width, height }
}

let storePromise: Promise<Store> | null = null

function getStore(): Promise<Store> {
  if (!storePromise) {
    storePromise = load('settings.json', { autoSave: false, defaults: {} })
  }
  return storePromise
}

export async function loadConfig(): Promise<AppConfig> {
  try {
    const store = await getStore()
    const saved = await store.get<Partial<AppConfig>>('config')
    return normalize(saved)
  } catch (err) {
    console.warn('读取配置失败，使用默认配置', err)
    return defaultConfig()
  }
}

export async function saveConfig(config: AppConfig): Promise<void> {
  try {
    const store = await getStore()
    await store.set('config', JSON.parse(JSON.stringify(config)))
    await store.save()
  } catch (err) {
    console.warn('保存配置失败', err)
  }
}
