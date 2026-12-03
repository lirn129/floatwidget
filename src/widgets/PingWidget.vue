<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { clamp } from '../lib/http'

interface PingResult {
  ok: boolean
  latencyMs: number | null
  error: string | null
}

const props = defineProps<{ options: Record<string, any> }>()

const loading = ref(false)
const latest = ref<PingResult | null>(null)
const samples = ref<Array<{ ok: boolean; latency: number | null }>>([])
const updatedAt = ref('')

let timer: number | undefined
let inflight = false

const label = computed(() => String(props.options.label || 'Ping'))
const host = computed(() => String(props.options.host || '').trim())
const port = computed(() => clamp(Number(props.options.port) || 443, 1, 65_535))
const intervalSec = computed(() => clamp(Number(props.options.interval) || 10, 2, 3600))
const timeoutMs = computed(() => clamp(Number(props.options.timeoutMs) || 3000, 200, 10_000))

const lossText = computed(() => {
  if (!samples.value.length) return '—'
  const lost = samples.value.filter((sample) => !sample.ok).length
  return `${((lost / samples.value.length) * 100).toFixed(0)}%`
})

const maxLatency = computed(() =>
  Math.max(
    1,
    ...samples.value.map((sample) => (sample.ok && sample.latency ? sample.latency : 0)),
  ),
)

function barHeight(sample: { ok: boolean; latency: number | null }): string {
  if (!sample.ok || !sample.latency) return '10%'
  return `${Math.max(12, Math.round((sample.latency / maxLatency.value) * 100))}%`
}

async function probe() {
  if (!host.value || inflight) return
  inflight = true
  loading.value = true

  try {
    const result = await invoke<PingResult>('tcp_ping', {
      host: host.value,
      port: port.value,
      timeoutMs: timeoutMs.value,
    })
    latest.value = result
    samples.value.push({ ok: result.ok, latency: result.latencyMs })
    if (samples.value.length > 20) samples.value.shift()
    updatedAt.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (err) {
    latest.value = { ok: false, latencyMs: null, error: String(err) }
    samples.value.push({ ok: false, latency: null })
    if (samples.value.length > 20) samples.value.shift()
  } finally {
    inflight = false
    loading.value = false
  }
}

function schedule() {
  if (timer) window.clearInterval(timer)
  timer = window.setInterval(() => void probe(), intervalSec.value * 1000)
}

function restart() {
  void probe()
  schedule()
}

onMounted(() => {
  void probe()
  schedule()
})

onUnmounted(() => {
  if (timer) window.clearInterval(timer)
})

watch(() => [props.options.host, props.options.port, props.options.interval, props.options.timeoutMs], restart)
</script>

<template>
  <div class="ping">
    <div class="ping-head">
      <span class="ping-label">
        {{ label }}
        <em>{{ host }}:{{ port }}</em>
      </span>
      <span class="ping-value" :class="{ bad: latest && !latest.ok }" :title="latest?.error || ''">
        {{ loading && !latest ? '···' : latest?.ok ? `${latest?.latencyMs?.toFixed(0)} ms` : '超时' }}
      </span>
    </div>

    <div class="spark">
      <i
        v-for="(sample, index) in samples"
        :key="index"
        :class="{ bad: !sample.ok }"
        :style="{ height: barHeight(sample) }"
        :title="sample.ok ? `${sample.latency?.toFixed(1)} ms` : '失败'"
      />
      <span v-if="!samples.length" class="spark-empty">等待样本</span>
    </div>

    <div class="ping-foot">
      <span>丢包 {{ lossText }}</span>
      <span>{{ updatedAt || '等待探测' }}</span>
      <span>每 {{ intervalSec }}s</span>
    </div>
  </div>
</template>

<style scoped>
.ping {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ping-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
}

.ping-label {
  font-size: 12px;
  font-weight: 600;
  color: rgba(230, 238, 250, 0.92);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.ping-label em {
  margin-left: 4px;
  font-style: normal;
  font-weight: 400;
  font-size: 9px;
  color: rgba(190, 205, 226, 0.4);
}

.ping-value {
  flex: 0 0 auto;
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  color: #7dd3a8;
}

.ping-value.bad {
  color: #ff9b9b;
}

.spark {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 30px;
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

.ping-foot {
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
