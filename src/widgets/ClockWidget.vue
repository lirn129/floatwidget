<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { pad2 } from '../lib/format'

const props = defineProps<{ options: Record<string, unknown> }>()

const now = ref(new Date())
let timer: number | undefined

onMounted(() => {
  timer = window.setInterval(() => {
    now.value = new Date()
  }, 1000)
})

onUnmounted(() => {
  if (timer) window.clearInterval(timer)
})

const showSeconds = computed(() => props.options.showSeconds !== false)
const showDate = computed(() => props.options.showDate !== false)

const time = computed(() => {
  const d = now.value
  const parts = [pad2(d.getHours()), pad2(d.getMinutes())]
  if (showSeconds.value) parts.push(pad2(d.getSeconds()))
  return parts.join(':')
})

const date = computed(() => {
  const d = now.value
  const week = '日一二三四五六'[d.getDay()]
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日 周${week}`
})
</script>

<template>
  <div class="clock">
    <div class="clock-time">{{ time }}</div>
    <div v-if="showDate" class="clock-date">{{ date }}</div>
  </div>
</template>

<style scoped>
.clock {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.clock-time {
  font-size: 34px;
  line-height: 1.05;
  font-weight: 600;
  letter-spacing: 0.02em;
  font-variant-numeric: tabular-nums;
  color: #f4f8ff;
}

.clock-date {
  font-size: 12px;
  color: rgba(214, 226, 244, 0.66);
}
</style>
