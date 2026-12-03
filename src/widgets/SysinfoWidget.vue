<script setup lang="ts">
import { computed } from 'vue'
import { useMetrics } from '../lib/metrics'
import { formatBytes, formatSpeed, formatUptime } from '../lib/format'

const props = defineProps<{ options: Record<string, unknown> }>()

const { metrics, error } = useMetrics()

const showNet = computed(() => props.options.showNet !== false)
const showSwap = computed(
  () => props.options.showSwap === true && (metrics.value?.swapTotal ?? 0) > 0,
)

const cpuPct = computed(() => clamp(metrics.value?.cpuUsage ?? 0))
const memPct = computed(() => {
  const m = metrics.value
  if (!m || m.memTotal <= 0) return 0
  return clamp((m.memUsed / m.memTotal) * 100)
})
const swapPct = computed(() => {
  const m = metrics.value
  if (!m || m.swapTotal <= 0) return 0
  return clamp((m.swapUsed / m.swapTotal) * 100)
})

function clamp(value: number): number {
  return Math.min(100, Math.max(0, value))
}
</script>

<template>
  <div class="sysinfo">
    <div class="metric">
      <div class="metric-head">
        <span>CPU</span>
        <span class="metric-value">{{ cpuPct.toFixed(0) }}%</span>
      </div>
      <div class="bar">
        <i :class="{ warn: cpuPct >= 80 }" :style="{ width: `${cpuPct}%` }" />
      </div>
    </div>

    <div class="metric">
      <div class="metric-head">
        <span>内存</span>
        <span class="metric-value">
          {{ metrics ? `${formatBytes(metrics.memUsed)} / ${formatBytes(metrics.memTotal)}` : '--' }}
        </span>
      </div>
      <div class="bar">
        <i :class="{ warn: memPct >= 85 }" :style="{ width: `${memPct}%` }" />
      </div>
    </div>

    <div v-if="showSwap" class="metric">
      <div class="metric-head">
        <span>交换分区</span>
        <span class="metric-value">
          {{ metrics ? `${formatBytes(metrics.swapUsed)} / ${formatBytes(metrics.swapTotal)}` : '--' }}
        </span>
      </div>
      <div class="bar">
        <i :class="{ warn: swapPct >= 70 }" :style="{ width: `${swapPct}%` }" />
      </div>
    </div>

    <div v-if="showNet" class="net">
      <span class="net-item down">↓ {{ formatSpeed(metrics?.rxBps ?? 0) }}</span>
      <span class="net-item up">↑ {{ formatSpeed(metrics?.txBps ?? 0) }}</span>
    </div>

    <div v-if="error" class="sysinfo-error">系统监控不可用</div>
    <div v-else-if="metrics" class="sysinfo-foot">
      <span>{{ metrics.hostName || metrics.osVersion }}</span>
      <span>运行 {{ formatUptime(metrics.uptime) }}</span>
    </div>
  </div>
</template>

<style scoped>
.sysinfo {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.metric {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.metric-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  font-size: 11px;
  color: rgba(214, 226, 244, 0.72);
}

.metric-value {
  font-variant-numeric: tabular-nums;
  color: rgba(232, 240, 252, 0.88);
}

.bar {
  height: 5px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
  overflow: hidden;
}

.bar i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(90deg, #4f8cff, #64d2ff);
  transition: width 0.45s ease;
}

.bar i.warn {
  background: linear-gradient(90deg, #ffb347, #ff6b6b);
}

.net {
  display: flex;
  gap: 10px;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.net-item.down {
  color: #64d2ff;
}

.net-item.up {
  color: #f7b267;
}

.sysinfo-foot {
  display: flex;
  justify-content: space-between;
  font-size: 10px;
  color: rgba(190, 205, 226, 0.45);
  border-top: 1px solid rgba(255, 255, 255, 0.06);
  padding-top: 6px;
}

.sysinfo-error {
  font-size: 10px;
  color: #ff9b9b;
}
</style>
