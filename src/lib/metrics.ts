import { onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

export interface Metrics {
  cpuUsage: number
  cpuCount: number
  memUsed: number
  memTotal: number
  swapUsed: number
  swapTotal: number
  rxBps: number
  txBps: number
  rxTotal: number
  txTotal: number
  uptime: number
  hostName: string
  osVersion: string
}

const metrics = ref<Metrics | null>(null)
const error = ref<string | null>(null)
let timer: number | undefined
let refCount = 0

async function tick() {
  try {
    metrics.value = await invoke<Metrics>('get_system_metrics')
    error.value = null
  } catch (err) {
    error.value = String(err)
  }
}

/** 多个系统监控挂件共享同一个 1s 轮询。 */
export function useMetrics() {
  onMounted(() => {
    refCount += 1
    if (!timer) {
      void tick()
      timer = window.setInterval(tick, 1000)
    }
  })

  onUnmounted(() => {
    refCount -= 1
    if (refCount <= 0 && timer) {
      window.clearInterval(timer)
      timer = undefined
    }
  })

  return { metrics, error }
}
