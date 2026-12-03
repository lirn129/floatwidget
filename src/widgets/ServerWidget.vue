<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { clamp, type HttpResult } from '../lib/http'

interface SshResult {
  ok: boolean
  exitCode: number | null
  stdout: string
  stderr: string
  elapsedMs: number
  error: string | null
}

interface Sample {
  ok: boolean
  latency: number
}

const props = defineProps<{ options: Record<string, any>; widgetId?: string }>()

const loading = ref(false)
const error = ref('')
const httpStatus = ref<number | null>(null)
const httpLatency = ref(0)
const sshResult = ref<SshResult | null>(null)
const updatedAt = ref('')
const samples = ref<Sample[]>([])

let timer: number | undefined
let inflight = false

const title = computed(() => String(props.options.title || '服务器'))
const mode = computed(() => String(props.options.mode || 'http'))
const intervalSec = computed(() => clamp(Number(props.options.interval) || 30, 10, 86_400))
const timeoutMs = computed(() => clamp(Number(props.options.timeoutMs) || 5000, 1000, 60_000))

const maxLatency = computed(() =>
  Math.max(1, ...samples.value.map((sample) => (sample.ok ? sample.latency : 0))),
)

const lossText = computed(() => {
  if (!samples.value.length) return '—'
  const failed = samples.value.filter((sample) => !sample.ok).length
  return `${Math.round((failed / samples.value.length) * 100)}%`
})

const successRate = computed(() => {
  if (!samples.value.length) return '—'
  const ok = samples.value.filter((sample) => sample.ok).length
  return `${Math.round((ok / samples.value.length) * 100)}%`
})

const badge = computed(() => {
  if (loading.value) return '···'
  if (error.value) return 'ERR'
  if (mode.value === 'http') return httpStatus.value ?? '—'
  return sshResult.value ? (sshResult.value.ok ? 'OK' : 'ERR') : '—'
})

function barHeight(sample: Sample): string {
  if (!sample.ok || sample.latency <= 0) return '10%'
  return `${Math.max(12, Math.round((sample.latency / maxLatency.value) * 100))}%`
}

function pushSample(ok: boolean, latency: number) {
  samples.value.push({ ok, latency })
  if (samples.value.length > 20) samples.value.shift()
}

async function refreshHttp() {
  const url = String(props.options.url || '').trim()
  if (!url) {
    error.value = '未配置健康检查 URL'
    return
  }
  const result = await invoke<HttpResult>('http_fetch', {
    request: {
      url,
      method: 'GET',
      headers: [],
      body: '',
      timeoutMs: timeoutMs.value,
    },
  })
  const expected = Number(props.options.expectedStatus) || 0
  const ok = expected === 0 ? result.ok : result.status === expected
  httpStatus.value = result.status
  httpLatency.value = result.elapsedMs
  if (!ok) error.value = `HTTP ${result.status}（期望 ${expected || '2xx'}）`
  pushSample(ok, result.elapsedMs)
}

async function refreshSsh() {
  if (!props.widgetId) {
    error.value = '缺少挂件 ID'
    return
  }
  const result = await invoke<SshResult>('ssh_exec', {
    id: props.widgetId,
    config: {
      host: String(props.options.host || '').trim(),
      port: clamp(Number(props.options.port) || 22, 1, 65_535),
      username: String(props.options.username || '').trim(),
      command: String(props.options.command || ''),
      timeoutMs: timeoutMs.value,
    },
  })
  sshResult.value = result
  pushSample(result.ok, result.elapsedMs)
  if (!result.ok && result.error) error.value = result.error
}

async function refresh() {
  if (inflight) return
  inflight = true
  loading.value = true
  error.value = ''

  try {
    if (mode.value === 'http') {
      await refreshHttp()
    } else {
      await refreshSsh()
    }
    updatedAt.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (err) {
    error.value = String(err)
    pushSample(false, 0)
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
  samples.value = []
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
  () =>
    [
      props.options.mode,
      props.options.url,
      props.options.expectedStatus,
      props.options.host,
      props.options.port,
      props.options.username,
      props.options.command,
      props.options.interval,
      props.options.timeoutMs,
    ].join('|'),
  restart,
)
</script>

<template>
  <div class="server">
    <div class="server-head">
      <span class="server-title">{{ title }}</span>
      <span class="server-badge" :class="{ bad: !!error, ok: !error && !loading }">
        {{ badge }}
      </span>
    </div>

    <template v-if="mode === 'http'">
      <div class="http-summary">
        <div class="stat">
          <span class="stat-label">状态</span>
          <span class="stat-value" :class="{ bad: !!error }">{{ httpStatus ?? '—' }}</span>
        </div>
        <div class="stat">
          <span class="stat-label">延迟</span>
          <span class="stat-value">{{ httpLatency }} ms</span>
        </div>
        <div class="stat">
          <span class="stat-label">可用率</span>
          <span class="stat-value">{{ successRate }}</span>
        </div>
      </div>
    </template>

    <template v-else>
      <div class="ssh-summary">
        <span :class="{ bad: !!error }">
          {{ sshResult?.ok ? '命令成功' : '命令失败' }}
        </span>
        <span class="muted">退出码 {{ sshResult?.exitCode ?? '—' }}</span>
        <span class="muted">{{ sshResult?.elapsedMs ?? 0 }} ms</span>
      </div>
      <div v-if="sshResult" class="ssh-output">
        <pre v-if="sshResult.stdout">{{ sshResult.stdout }}</pre>
        <pre v-if="sshResult.stderr" class="stderr">{{ sshResult.stderr }}</pre>
        <span v-if="!sshResult.stdout && !sshResult.stderr" class="muted">（无输出）</span>
      </div>
    </template>

    <div v-if="error" class="server-error" :title="error">{{ error }}</div>

    <div class="spark">
      <i
        v-for="(sample, index) in samples"
        :key="index"
        :class="{ bad: !sample.ok }"
        :style="{ height: barHeight(sample) }"
        :title="sample.ok ? `${sample.latency} ms` : '失败'"
      />
      <span v-if="!samples.length" class="spark-empty">等待样本</span>
    </div>

    <div class="server-foot">
      <span>{{ updatedAt || '等待探测' }}</span>
      <span>失败 {{ lossText }}</span>
      <span>每 {{ intervalSec }}s</span>
    </div>
  </div>
</template>

<style scoped>
.server {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.server-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.server-title {
  font-size: 12px;
  font-weight: 600;
  color: rgba(230, 238, 250, 0.92);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.server-badge {
  flex: 0 0 auto;
  min-width: 30px;
  padding: 1px 6px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
  color: rgba(214, 226, 244, 0.5);
  font-size: 9px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.server-badge.ok {
  color: #7dd3a8;
  background: rgba(125, 211, 168, 0.12);
}

.server-badge.bad {
  color: #ff9b9b;
  background: rgba(255, 107, 107, 0.14);
}

.http-summary {
  display: flex;
  gap: 16px;
}

.stat {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.stat-label {
  font-size: 9px;
  color: rgba(190, 205, 226, 0.42);
}

.stat-value {
  font-size: 16px;
  font-variant-numeric: tabular-nums;
  color: #eaf2ff;
}

.stat-value.bad {
  color: #ff9b9b;
}

.ssh-summary {
  display: flex;
  gap: 12px;
  font-size: 10px;
  color: #7dd3a8;
  font-variant-numeric: tabular-nums;
}

.ssh-summary .bad {
  color: #ff9b9b;
}

.muted {
  color: rgba(190, 205, 226, 0.45);
}

.ssh-output {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 6px 8px;
  border-radius: 7px;
  background: rgba(0, 0, 0, 0.18);
  border: 1px solid rgba(255, 255, 255, 0.06);
}

.ssh-output::-webkit-scrollbar {
  width: 5px;
  height: 5px;
}

.ssh-output::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.16);
  border-radius: 999px;
}

pre {
  margin: 0;
  font-family: 'JetBrains Mono', 'Cascadia Code', 'DejaVu Sans Mono', monospace;
  font-size: 10px;
  line-height: 1.5;
  color: rgba(226, 236, 250, 0.82);
  white-space: pre-wrap;
  word-break: break-word;
}

pre.stderr {
  color: #ff9b9b;
}

.server-error {
  padding: 5px 7px;
  border-radius: 6px;
  background: rgba(255, 107, 107, 0.08);
  border: 1px solid rgba(255, 107, 107, 0.18);
  font-size: 10px;
  color: #ff9b9b;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.spark {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 24px;
  padding: 2px 0;
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.03);
}

.spark i {
  flex: 1 1 0;
  max-width: 12px;
  min-width: 2px;
  border-radius: 2px 2px 0 0;
  background: linear-gradient(180deg, #64d2ff, #3b6fd4);
  transition: height 0.3s ease;
}

.spark i.bad {
  background: #ff6b6b;
}

.spark-empty {
  margin: auto;
  font-size: 9px;
  color: rgba(190, 205, 226, 0.3);
}

.server-foot {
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
