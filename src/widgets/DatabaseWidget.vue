<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { clamp } from '../lib/http'

interface DbResult {
  columns: string[]
  rows: unknown[][]
  truncated: boolean
  elapsedMs: number
}

const props = defineProps<{ options: Record<string, any>; widgetId?: string }>()

const loading = ref(false)
const error = ref('')
const result = ref<DbResult | null>(null)
const updatedAt = ref('')

let timer: number | undefined
let inflight = false

const title = computed(() => String(props.options.title || '数据库'))
const driver = computed(() => String(props.options.driver || 'postgres'))
const intervalSec = computed(() => clamp(Number(props.options.interval) || 60, 10, 86_400))
const rowLimit = computed(() => clamp(Number(props.options.limit) || 10, 1, 200))

function formatCell(value: unknown): string {
  if (value === null || value === undefined) return 'NULL'
  if (typeof value === 'object') {
    try {
      return JSON.stringify(value)
    } catch {
      return String(value)
    }
  }
  return String(value)
}

async function refresh() {
  const query = String(props.options.query || '').trim()
  if (!props.widgetId) {
    error.value = '缺少挂件 ID'
    return
  }
  if (!query) {
    error.value = '未配置 SQL'
    return
  }
  if (inflight) return
  inflight = true
  loading.value = true
  error.value = ''

  try {
    const data = await invoke<DbResult>('db_query', {
      id: props.widgetId,
      config: {
        driver: driver.value,
        host: String(props.options.host || ''),
        port: Number(props.options.port) || 0,
        database: String(props.options.database || ''),
        username: String(props.options.username || ''),
        query,
        limit: rowLimit.value,
      },
    })
    result.value = data
    updatedAt.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (err) {
    error.value = String(err)
    result.value = null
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
  () =>
    [
      props.options.driver,
      props.options.host,
      props.options.port,
      props.options.database,
      props.options.username,
      props.options.query,
      props.options.limit,
      props.options.interval,
    ].join('|'),
  restart,
)
</script>

<template>
  <div class="db">
    <div class="db-head">
      <span class="db-title">{{ title }}</span>
      <span class="db-badge" :class="{ bad: !!error, ok: !error && result }">
        {{ loading ? '···' : error ? 'ERR' : `${result?.rows.length ?? 0} 行` }}
      </span>
    </div>

    <div v-if="error" class="db-error" :title="error">{{ error }}</div>

    <div v-else class="db-table-wrap">
      <table v-if="result && result.rows.length">
        <thead>
          <tr>
            <th v-for="(column, index) in result.columns" :key="index">{{ column }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, rowIndex) in result.rows" :key="rowIndex">
            <td v-for="(cell, cellIndex) in row" :key="cellIndex" :title="formatCell(cell)">
              {{ formatCell(cell) }}
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else-if="result" class="db-empty">查询成功，无数据</div>
      <div v-else class="db-empty">等待查询…</div>
    </div>

    <div class="db-foot">
      <span>{{ updatedAt || '等待刷新' }}</span>
      <span>{{ result?.elapsedMs ?? 0 }} ms</span>
      <span v-if="result?.truncated">已截断</span>
      <span>每 {{ intervalSec }}s</span>
    </div>
  </div>
</template>

<style scoped>
.db {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.db-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.db-title {
  font-size: 12px;
  font-weight: 600;
  color: rgba(230, 238, 250, 0.92);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.db-badge {
  flex: 0 0 auto;
  min-width: 34px;
  padding: 1px 6px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
  color: rgba(214, 226, 244, 0.5);
  font-size: 9px;
  text-align: center;
}

.db-badge.ok {
  color: #7dd3a8;
  background: rgba(125, 211, 168, 0.12);
}

.db-badge.bad {
  color: #ff9b9b;
  background: rgba(255, 107, 107, 0.14);
}

.db-table-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 8px;
  background: rgba(0, 0, 0, 0.14);
}

.db-table-wrap::-webkit-scrollbar {
  width: 6px;
  height: 6px;
}

.db-table-wrap::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.18);
  border-radius: 999px;
}

table {
  border-collapse: collapse;
  width: max-content;
  min-width: 100%;
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 4px 8px;
  text-align: left;
  font-weight: 600;
  color: rgba(214, 226, 244, 0.72);
  background: #151c28;
  border-bottom: 1px solid rgba(255, 255, 255, 0.1);
  white-space: nowrap;
}

td {
  padding: 3px 8px;
  color: rgba(230, 238, 250, 0.85);
  border-bottom: 1px solid rgba(255, 255, 255, 0.045);
  white-space: nowrap;
  max-width: 200px;
  overflow: hidden;
  text-overflow: ellipsis;
}

tbody tr:hover td {
  background: rgba(79, 140, 255, 0.08);
}

.db-empty {
  padding: 12px;
  font-size: 10px;
  color: rgba(190, 205, 226, 0.4);
}

.db-error {
  flex: 1;
  overflow: auto;
  padding: 8px;
  border-radius: 8px;
  border: 1px solid rgba(255, 107, 107, 0.2);
  background: rgba(255, 107, 107, 0.06);
  font-size: 10px;
  line-height: 1.5;
  color: #ff9b9b;
  white-space: pre-wrap;
  word-break: break-word;
}

.db-foot {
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
