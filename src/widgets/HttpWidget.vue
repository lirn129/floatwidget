<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  clamp,
  displayValue,
  getByPath,
  parseHeaders,
  type HttpField,
  type HttpResult,
} from '../lib/http'

const props = defineProps<{ options: Record<string, any> }>()

const loading = ref(false)
const error = ref('')
const status = ref<number | null>(null)
const data = ref<unknown>(null)
const truncated = ref(false)
const updatedAt = ref('')

let timer: number | undefined
let inflight = false

const title = computed(() => String(props.options.title || 'HTTP'))
const intervalSec = computed(() => clamp(Number(props.options.interval) || 60, 5, 86_400))
const fields = computed<HttpField[]>(() =>
  Array.isArray(props.options.fields)
    ? props.options.fields.filter((field: unknown) => field && typeof field === 'object')
    : [],
)

function valueFor(field: HttpField): string {
  if (!field.path) return displayValue(data.value)
  return displayValue(getByPath(data.value, field.path))
}

async function refresh() {
  const url = String(props.options.url || '').trim()
  if (!url) {
    error.value = '未配置 URL'
    return
  }
  if (inflight) return
  inflight = true
  loading.value = true
  error.value = ''

  try {
    const result = await invoke<HttpResult>('http_fetch', {
      request: {
        url,
        method: String(props.options.method || 'GET'),
        headers: parseHeaders(String(props.options.headers || '')),
        body: String(props.options.body || ''),
        timeoutMs: 15_000,
      },
    })

    status.value = result.status
    truncated.value = result.truncated

    if (!result.ok) {
      error.value = `HTTP ${result.status}`
      data.value = null
      return
    }

    const contentType = (result.contentType || '').toLowerCase()
    const body = result.body.trim()
    if (contentType.includes('json') || body.startsWith('{') || body.startsWith('[')) {
      try {
        data.value = JSON.parse(body)
      } catch {
        data.value = body
      }
    } else {
      data.value = body
    }
    updatedAt.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (err) {
    error.value = String(err)
    data.value = null
  } finally {
    inflight = false
    loading.value = false
  }
}

function schedule() {
  if (timer) window.clearInterval(timer)
  timer = window.setInterval(() => void refresh(), intervalSec.value * 1000)
}

function restart() {
  void refresh()
  schedule()
}

onMounted(() => {
  void refresh()
  schedule()
})

onUnmounted(() => {
  if (timer) window.clearInterval(timer)
})

watch(
  () => [
    props.options.url,
    props.options.interval,
    props.options.method,
    props.options.headers,
    props.options.body,
  ],
  restart,
)
</script>

<template>
  <div class="http">
    <div class="http-head">
      <span class="http-title">{{ title }}</span>
      <span class="http-badge" :class="{ bad: !!error, ok: !error && status !== null }">
        {{ loading ? '···' : error ? 'ERR' : status ?? '—' }}
      </span>
    </div>

    <div v-for="(field, index) in fields" :key="index" class="http-row">
      <span class="http-label">{{ field.label || '值' }}</span>
      <span class="http-value" :title="valueFor(field)">
        {{ (field.prefix || '') + valueFor(field) + (field.suffix || '') }}
      </span>
    </div>

    <div v-if="!fields.length && !error" class="http-body">{{ displayValue(data) }}</div>
    <div v-if="error" class="http-error" :title="error">{{ error }}</div>

    <div class="http-foot">
      <span>{{ updatedAt || '等待刷新' }}</span>
      <span v-if="truncated">已截断</span>
      <span>每 {{ intervalSec }}s</span>
    </div>
  </div>
</template>

<style scoped>
.http {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.http-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.http-title {
  font-size: 12px;
  font-weight: 600;
  color: rgba(230, 238, 250, 0.92);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.http-badge {
  flex: 0 0 auto;
  min-width: 28px;
  padding: 1px 5px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
  color: rgba(214, 226, 244, 0.5);
  font-size: 9px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.http-badge.ok {
  color: #7dd3a8;
  background: rgba(125, 211, 168, 0.12);
}

.http-badge.bad {
  color: #ff9b9b;
  background: rgba(255, 107, 107, 0.14);
}

.http-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
  font-size: 11px;
}

.http-label {
  color: rgba(200, 214, 234, 0.55);
}

.http-value {
  color: #eaf2ff;
  font-variant-numeric: tabular-nums;
  max-width: 68%;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.http-body {
  font-size: 11px;
  line-height: 1.5;
  color: rgba(226, 236, 250, 0.8);
  max-height: 72px;
  overflow: hidden;
  word-break: break-all;
}

.http-error {
  font-size: 10px;
  color: #ff9b9b;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.http-foot {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  padding-top: 5px;
  border-top: 1px solid rgba(255, 255, 255, 0.06);
  font-size: 9px;
  color: rgba(190, 205, 226, 0.36);
  font-variant-numeric: tabular-nums;
}
</style>
