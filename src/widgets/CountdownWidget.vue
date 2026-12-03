<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { pad2 } from '../lib/format'

const props = defineProps<{ options: Record<string, unknown> }>()

const now = ref(Date.now())
let timer: number | undefined

onMounted(() => {
  timer = window.setInterval(() => {
    now.value = Date.now()
  }, 1000)
})

onUnmounted(() => {
  if (timer) window.clearInterval(timer)
})

const label = computed(() => String(props.options.label || '倒计时'))
const targetMs = computed(() => new Date(String(props.options.target ?? '')).getTime())
const valid = computed(() => Number.isFinite(targetMs.value))
const remaining = computed(() => (valid.value ? Math.max(0, targetMs.value - now.value) : 0))
const ended = computed(() => valid.value && remaining.value <= 0)

const parts = computed(() => {
  const total = Math.floor(remaining.value / 1000)
  return {
    days: Math.floor(total / 86400),
    hours: Math.floor((total % 86400) / 3600),
    minutes: Math.floor((total % 3600) / 60),
    seconds: total % 60,
  }
})

const targetText = computed(() => {
  if (!valid.value) return '未设置目标时间'
  const d = new Date(targetMs.value)
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`
})
</script>

<template>
  <div class="countdown">
    <div class="countdown-head">
      <span class="countdown-label">{{ label }}</span>
      <span class="countdown-target">{{ targetText }}</span>
    </div>

    <div v-if="valid" class="countdown-grid" :class="{ ended }">
      <div class="unit">
        <strong>{{ parts.days }}</strong>
        <span>天</span>
      </div>
      <div class="unit">
        <strong>{{ pad2(parts.hours) }}</strong>
        <span>时</span>
      </div>
      <div class="unit">
        <strong>{{ pad2(parts.minutes) }}</strong>
        <span>分</span>
      </div>
      <div class="unit">
        <strong>{{ pad2(parts.seconds) }}</strong>
        <span>秒</span>
      </div>
    </div>

    <div v-if="ended" class="countdown-ended">已到达目标时间</div>
  </div>
</template>

<style scoped>
.countdown-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}

.countdown-label {
  font-size: 12px;
  font-weight: 600;
  color: rgba(226, 236, 250, 0.9);
}

.countdown-target {
  font-size: 10px;
  color: rgba(200, 214, 234, 0.5);
}

.countdown-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
}

.unit {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 1px;
  padding: 5px 2px;
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.05);
}

.unit strong {
  font-size: 18px;
  font-variant-numeric: tabular-nums;
  color: #eaf2ff;
}

.unit span {
  font-size: 10px;
  color: rgba(200, 214, 234, 0.55);
}

.countdown-grid.ended .unit strong {
  color: #7dd3a8;
}

.countdown-ended {
  margin-top: 6px;
  font-size: 11px;
  color: #7dd3a8;
}
</style>
