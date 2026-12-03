import { pad2 } from './format'

export interface HttpField {
  label: string
  path: string
  prefix?: string
  suffix?: string
}

export interface HttpResult {
  status: number
  ok: boolean
  contentType: string | null
  body: string
  truncated: boolean
  elapsedMs: number
}

export interface FeedItem {
  title: string
  link: string | null
  published: string | null
  summary: string | null
}

export interface FeedResult {
  title: string
  items: FeedItem[]
}

export interface HeaderPair {
  name: string
  value: string
}

/** 支持 `a.b[0].c` 形式的 JSON 路径。 */
export function getByPath(input: unknown, path: string): unknown {
  if (!path) return input
  const parts = path
    .replace(/\[(\d+)\]/g, '.$1')
    .split('.')
    .map((part) => part.trim())
    .filter(Boolean)

  let current: unknown = input
  for (const part of parts) {
    if (current === null || current === undefined) return undefined
    if (typeof current !== 'object') return undefined
    current = (current as Record<string, unknown>)[part]
  }
  return current
}

export function displayValue(value: unknown): string {
  if (value === null || value === undefined) return '—'
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  try {
    return JSON.stringify(value)
  } catch {
    return String(value)
  }
}

/** 把多行 `Key: Value` 文本解析为请求头。 */
export function parseHeaders(raw: string): HeaderPair[] {
  return raw
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line && line.includes(':'))
    .map((line) => {
      const index = line.indexOf(':')
      return {
        name: line.slice(0, index).trim(),
        value: line.slice(index + 1).trim(),
      }
    })
    .filter((header) => header.name.length > 0)
}

export function formatRelative(iso: string | null): string {
  if (!iso) return ''
  const timestamp = new Date(iso).getTime()
  if (!Number.isFinite(timestamp)) return ''

  const diff = Date.now() - timestamp
  const minutes = Math.floor(diff / 60000)
  if (minutes < 1) return '刚刚'
  if (minutes < 60) return `${minutes} 分钟前`

  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} 小时前`

  const days = Math.floor(hours / 24)
  if (days < 30) return `${days} 天前`

  const date = new Date(timestamp)
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`
}

export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min
  return Math.min(max, Math.max(min, value))
}
