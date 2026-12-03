<script setup lang="ts">
import type { AppConfig, WidgetConfig, WidgetType } from '../lib/config'
import { defaultConfig, defaultOptions, WIDGET_TYPES } from '../lib/config'
import { widgetRegistry } from '../widgets/registry'
import { invoke } from '@tauri-apps/api/core'
import { onMounted, reactive, watch } from 'vue'

const props = defineProps<{ config: AppConfig; selectedId: string | null }>()
const emit = defineEmits<{ add: [type: WidgetType]; locate: [id: string] }>()

const passwordDraft = reactive<Record<string, string>>({})
const secretSaved = reactive<Record<string, boolean>>({})
const secretStatus = reactive<Record<string, string>>({})

function opt(widget: WidgetConfig): Record<string, any> {
  return widget.options
}

function moveWidget(index: number, delta: number) {
  const next = index + delta
  if (next < 0 || next >= props.config.widgets.length) return
  const [item] = props.config.widgets.splice(index, 1)
  props.config.widgets.splice(next, 0, item)
}

function removeWidget(index: number) {
  props.config.widgets.splice(index, 1)
}

function resetAll() {
  const fresh = defaultConfig()
  props.config.opacity = fresh.opacity
  props.config.widgets = fresh.widgets
}

function toLocalInput(value: unknown): string {
  const date = new Date(String(value ?? ''))
  if (Number.isNaN(date.getTime())) return ''
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`
}

function setTarget(widget: WidgetConfig, event: Event) {
  const raw = (event.target as HTMLInputElement).value
  if (!raw) {
    widget.options.target = ''
    return
  }
  const date = new Date(raw)
  widget.options.target = Number.isNaN(date.getTime()) ? '' : date.toISOString()
}

function fieldsOf(widget: WidgetConfig): Array<{ label: string; path: string }> {
  if (!Array.isArray(widget.options.fields)) {
    widget.options.fields = []
  }
  return widget.options.fields as Array<{ label: string; path: string }>
}

function addHttpField(widget: WidgetConfig) {
  fieldsOf(widget).push({ label: '值', path: '' })
}

function resetWidgetOptions(widget: WidgetConfig) {
  widget.options = defaultOptions(widget.type)
}

async function refreshSecret(widget: WidgetConfig) {
  const account = secretAccount(widget)
  if (!account) return
  try {
    secretSaved[widget.id] = await invoke<boolean>('secret_has', { account })
  } catch {
    secretSaved[widget.id] = false
  }
}

function secretAccount(widget: WidgetConfig): string | null {
  if (widget.type === 'database') return `db:${widget.id}`
  if (widget.type === 'server' && String(widget.options.mode) === 'ssh') return `ssh:${widget.id}`
  return null
}

function refreshAllSecrets() {
  for (const widget of props.config.widgets) {
    if (secretAccount(widget)) void refreshSecret(widget)
  }
}

async function savePassword(widget: WidgetConfig) {
  const account = secretAccount(widget)
  if (!account) return
  const secret = (passwordDraft[widget.id] || '').trim()
  if (!secret) {
    secretStatus[widget.id] = '请输入密码'
    return
  }
  secretStatus[widget.id] = ''
  try {
    await invoke('secret_set', { account, secret })
    passwordDraft[widget.id] = ''
    secretSaved[widget.id] = true
    secretStatus[widget.id] = '已写入钥匙串'
  } catch (err) {
    secretStatus[widget.id] = String(err)
  }
}

async function clearPassword(widget: WidgetConfig) {
  const account = secretAccount(widget)
  if (!account) return
  secretStatus[widget.id] = ''
  try {
    await invoke('secret_delete', { account })
    secretSaved[widget.id] = false
    secretStatus[widget.id] = '已清除'
  } catch (err) {
    secretStatus[widget.id] = String(err)
  }
}

onMounted(refreshAllSecrets)
watch(
  () =>
    props.config.widgets
      .map((widget) => `${widget.id}:${widget.type}:${widget.options.mode ?? ''}`)
      .join(','),
  refreshAllSecrets,
)
</script>

<template>
  <div class="panel-body">
    <section class="block">
      <div class="block-label">
        <span>挂件</span>
        <span class="muted">{{ config.widgets.length }} 个</span>
      </div>

      <div
        v-for="(widget, index) in config.widgets"
        :id="`widget-${widget.id}`"
        :key="widget.id"
        class="widget-row"
        :class="{ selected: selectedId === widget.id, disabled: !widget.enabled }"
      >
        <div class="widget-main">
          <span class="widget-icon">{{ widgetRegistry[widget.type].icon }}</span>
          <div class="widget-meta">
            <strong>{{ widgetRegistry[widget.type].name }}</strong>
            <span>{{ widgetRegistry[widget.type].description }}</span>
          </div>
          <label class="switch" :title="widget.enabled ? '点击隐藏' : '点击显示'">
            <input v-model="widget.enabled" type="checkbox" />
            <i />
          </label>
        </div>

        <div class="widget-actions">
          <button class="mini-btn" title="定位窗口" @click="emit('locate', widget.id)">◎</button>
          <button class="mini-btn" title="上移" @click="moveWidget(index, -1)">↑</button>
          <button class="mini-btn" title="下移" @click="moveWidget(index, 1)">↓</button>
          <button class="mini-btn" title="恢复该挂件默认选项" @click="resetWidgetOptions(widget)">↺</button>
          <button class="mini-btn danger" title="删除" @click="removeWidget(index)">✕</button>
        </div>

        <div v-if="widget.type === 'clock'" class="widget-options">
          <label class="check"><input v-model="opt(widget).showSeconds" type="checkbox" /> 显示秒</label>
          <label class="check"><input v-model="opt(widget).showDate" type="checkbox" /> 显示日期</label>
        </div>

        <div v-else-if="widget.type === 'countdown'" class="widget-options column">
          <label class="field">
            <span>标题</span>
            <input v-model="opt(widget).label" type="text" placeholder="例如：春节" />
          </label>
          <label class="field">
            <span>目标时间</span>
            <input
              :value="toLocalInput(opt(widget).target)"
              type="datetime-local"
              @change="setTarget(widget, $event)"
            />
          </label>
        </div>

        <div v-else-if="widget.type === 'sysinfo'" class="widget-options">
          <label class="check"><input v-model="opt(widget).showNet" type="checkbox" /> 显示网速</label>
          <label class="check"><input v-model="opt(widget).showSwap" type="checkbox" /> 显示交换分区</label>
        </div>

        <div v-else-if="widget.type === 'http'" class="widget-options column">
          <label class="field">
            <span>标题</span>
            <input v-model="opt(widget).title" type="text" placeholder="例如：API 状态" />
          </label>
          <label class="field">
            <span>URL</span>
            <input v-model="opt(widget).url" type="text" placeholder="https://..." />
          </label>
          <div class="field-row">
            <label class="field">
              <span>方法</span>
              <select v-model="opt(widget).method">
                <option>GET</option>
                <option>POST</option>
                <option>PUT</option>
                <option>PATCH</option>
                <option>DELETE</option>
              </select>
            </label>
            <label class="field">
              <span>间隔(秒)</span>
              <input v-model.number="opt(widget).interval" type="number" min="5" />
            </label>
          </div>
          <label class="field">
            <span>Headers</span>
            <textarea v-model="opt(widget).headers" rows="2" placeholder="Authorization: Bearer xxx" />
          </label>
          <label v-if="opt(widget).method !== 'GET'" class="field">
            <span>Body</span>
            <textarea v-model="opt(widget).body" rows="2" placeholder='{"key":"value"}' />
          </label>
          <div class="fields">
            <div v-for="(field, fieldIndex) in fieldsOf(widget)" :key="fieldIndex" class="field-row">
              <input v-model="field.label" class="flex1" type="text" placeholder="名称" />
              <input v-model="field.path" class="flex1" type="text" placeholder="json.path" />
              <button class="mini-btn danger" @click="fieldsOf(widget).splice(fieldIndex, 1)">✕</button>
            </div>
            <button class="ghost-btn" @click="addHttpField(widget)">+ 字段</button>
          </div>
        </div>

        <div v-else-if="widget.type === 'rss'" class="widget-options column">
          <label class="field">
            <span>标题</span>
            <input v-model="opt(widget).title" type="text" placeholder="订阅名称" />
          </label>
          <label class="field">
            <span>订阅 URL</span>
            <input v-model="opt(widget).url" type="text" placeholder="https://example.com/feed.xml" />
          </label>
          <div class="field-row">
            <label class="field">
              <span>条数</span>
              <input v-model.number="opt(widget).limit" type="number" min="1" max="20" />
            </label>
            <label class="field">
              <span>间隔(秒)</span>
              <input v-model.number="opt(widget).interval" type="number" min="30" />
            </label>
          </div>
        </div>

        <div v-else-if="widget.type === 'ping'" class="widget-options column">
          <label class="field">
            <span>名称</span>
            <input v-model="opt(widget).label" type="text" placeholder="例如：公司网关" />
          </label>
          <div class="field-row">
            <label class="field">
              <span>主机</span>
              <input v-model="opt(widget).host" type="text" placeholder="1.1.1.1" />
            </label>
            <label class="field">
              <span>端口</span>
              <input v-model.number="opt(widget).port" type="number" min="1" max="65535" />
            </label>
          </div>
          <div class="field-row">
            <label class="field">
              <span>间隔(秒)</span>
              <input v-model.number="opt(widget).interval" type="number" min="2" />
            </label>
            <label class="field">
              <span>超时(ms)</span>
              <input v-model.number="opt(widget).timeoutMs" type="number" min="200" max="10000" />
            </label>
          </div>
        </div>

        <div v-else-if="widget.type === 'database'" class="widget-options column">
          <div class="field-row">
            <label class="field">
              <span>标题</span>
              <input v-model="opt(widget).title" type="text" placeholder="例如：业务库" />
            </label>
            <label class="field">
              <span>类型</span>
              <select v-model="opt(widget).driver">
                <option value="postgres">PostgreSQL</option>
                <option value="mysql">MySQL</option>
                <option value="sqlite">SQLite</option>
              </select>
            </label>
          </div>

          <template v-if="opt(widget).driver !== 'sqlite'">
            <div class="field-row">
              <label class="field">
                <span>主机</span>
                <input v-model="opt(widget).host" type="text" placeholder="127.0.0.1" />
              </label>
              <label class="field">
                <span>端口</span>
                <input v-model.number="opt(widget).port" type="number" min="1" max="65535" />
              </label>
            </div>
            <div class="field-row">
              <label class="field">
                <span>数据库</span>
                <input v-model="opt(widget).database" type="text" placeholder="dbname" />
              </label>
              <label class="field">
                <span>用户名</span>
                <input v-model="opt(widget).username" type="text" placeholder="user" />
              </label>
            </div>
            <div class="field secret-row">
              <span>密码</span>
              <input
                v-model="passwordDraft[widget.id]"
                type="password"
                placeholder="只写入系统钥匙串"
              />
              <button class="ghost-btn" @click="savePassword(widget)">保存</button>
              <button v-if="secretSaved[widget.id]" class="ghost-btn" @click="clearPassword(widget)">
                清除
              </button>
              <span class="secret-state" :class="{ saved: secretSaved[widget.id] }">
                {{ secretSaved[widget.id] ? '已保存' : '未保存' }}
              </span>
            </div>
          </template>
          <label v-else class="field">
            <span>文件路径</span>
            <input v-model="opt(widget).database" type="text" placeholder="/path/to/data.db" />
          </label>

          <label class="field">
            <span>SQL</span>
            <textarea
              v-model="opt(widget).query"
              rows="4"
              placeholder="select * from ... limit 10"
            />
          </label>

          <div class="field-row">
            <label class="field">
              <span>行数</span>
              <input v-model.number="opt(widget).limit" type="number" min="1" max="200" />
            </label>
            <label class="field">
              <span>间隔(秒)</span>
              <input v-model.number="opt(widget).interval" type="number" min="10" />
            </label>
          </div>

          <p class="hint">
            只允许 SELECT / WITH / SHOW / EXPLAIN / PRAGMA 单条查询；密码保存在系统钥匙串，不写入配置文件。
          </p>
          <p v-if="secretStatus[widget.id]" class="secret-message">{{ secretStatus[widget.id] }}</p>
        </div>

        <div v-else-if="widget.type === 'server'" class="widget-options column">
          <div class="field-row">
            <label class="field">
              <span>标题</span>
              <input v-model="opt(widget).title" type="text" placeholder="例如：80 服务器" />
            </label>
            <label class="field">
              <span>方式</span>
              <select v-model="opt(widget).mode">
                <option value="http">HTTP 探针</option>
                <option value="ssh">SSH 命令</option>
              </select>
            </label>
          </div>

          <template v-if="opt(widget).mode === 'http'">
            <label class="field">
              <span>URL</span>
              <input v-model="opt(widget).url" type="text" placeholder="https://example.com/health" />
            </label>
            <div class="field-row">
              <label class="field">
                <span>期望状态</span>
                <input
                  v-model.number="opt(widget).expectedStatus"
                  type="number"
                  min="0"
                  max="599"
                />
              </label>
              <label class="field">
                <span>间隔(秒)</span>
                <input v-model.number="opt(widget).interval" type="number" min="10" />
              </label>
              <label class="field">
                <span>超时(ms)</span>
                <input v-model.number="opt(widget).timeoutMs" type="number" min="1000" />
              </label>
            </div>
            <p class="hint">期望状态设为 0 表示只要求请求成功（任意 2xx/3xx）。</p>
          </template>

          <template v-else>
            <div class="field-row">
              <label class="field">
                <span>主机</span>
                <input v-model="opt(widget).host" type="text" placeholder="192.168.31.80" />
              </label>
              <label class="field">
                <span>端口</span>
                <input v-model.number="opt(widget).port" type="number" min="1" max="65535" />
              </label>
            </div>
            <label class="field">
              <span>用户名</span>
              <input v-model="opt(widget).username" type="text" placeholder="lirn" />
            </label>
            <div class="field secret-row">
              <span>密码</span>
              <input
                v-model="passwordDraft[widget.id]"
                type="password"
                placeholder="只写入系统钥匙串"
              />
              <button class="ghost-btn" @click="savePassword(widget)">保存</button>
              <button v-if="secretSaved[widget.id]" class="ghost-btn" @click="clearPassword(widget)">
                清除
              </button>
              <span class="secret-state" :class="{ saved: secretSaved[widget.id] }">
                {{ secretSaved[widget.id] ? '已保存' : '未保存' }}
              </span>
            </div>
            <label class="field">
              <span>命令</span>
              <textarea
                v-model="opt(widget).command"
                rows="3"
                placeholder="uptime; free -m; df -h /"
              />
            </label>
            <div class="field-row">
              <label class="field">
                <span>间隔(秒)</span>
                <input v-model.number="opt(widget).interval" type="number" min="10" />
              </label>
              <label class="field">
                <span>超时(ms)</span>
                <input v-model.number="opt(widget).timeoutMs" type="number" min="2000" />
              </label>
            </div>
            <p class="hint">
              SSH 使用密码认证，暂不校验主机指纹，建议仅在内网使用；密码保存在系统钥匙串。
            </p>
          </template>

          <p v-if="secretStatus[widget.id]" class="secret-message">{{ secretStatus[widget.id] }}</p>
        </div>
      </div>
    </section>

    <section class="block">
      <div class="block-label"><span>添加挂件</span></div>
      <div class="add-grid">
        <button v-for="type in WIDGET_TYPES" :key="type" class="add-btn" @click="emit('add', type)">
          <span>{{ widgetRegistry[type].icon }}</span>
          {{ widgetRegistry[type].name }}
        </button>
      </div>
    </section>

    <section class="block">
      <button class="ghost-btn wide" @click="resetAll">恢复默认挂件</button>
      <p class="tip">
        提示：挂件窗口锁定后鼠标穿透；可从托盘「编辑模式」或全局快捷键恢复。管理窗口关闭后会最小化到托盘。
      </p>
    </section>
  </div>
</template>

<style scoped>
.panel-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 18px 24px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.panel-body::-webkit-scrollbar {
  width: 8px;
}

.panel-body::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.16);
  border-radius: 999px;
}

.block {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.block-label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  color: rgba(214, 226, 244, 0.66);
}

.muted {
  color: rgba(214, 226, 244, 0.4);
  font-variant-numeric: tabular-nums;
}

.widget-row {
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: 10px 12px;
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.04);
  border: 1px solid rgba(255, 255, 255, 0.06);
  transition: border-color 0.15s ease;
}

.widget-row.selected {
  border-color: rgba(79, 140, 255, 0.65);
  box-shadow: 0 0 0 1px rgba(79, 140, 255, 0.25);
}

.widget-row.disabled {
  opacity: 0.55;
}

.widget-main {
  display: flex;
  align-items: center;
  gap: 10px;
}

.widget-icon {
  font-size: 17px;
}

.widget-meta {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.widget-meta strong {
  font-size: 13px;
  font-weight: 600;
}

.widget-meta span {
  font-size: 10px;
  color: rgba(200, 214, 234, 0.45);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.widget-actions {
  display: flex;
  gap: 5px;
  justify-content: flex-end;
}

.widget-options {
  display: flex;
  gap: 14px;
  padding-top: 2px;
}

.widget-options.column {
  flex-direction: column;
  gap: 7px;
}

.check {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11px;
  color: rgba(214, 226, 244, 0.72);
}

.field {
  display: grid;
  grid-template-columns: 80px minmax(0, 1fr);
  align-items: start;
  gap: 8px;
  font-size: 11px;
  color: rgba(214, 226, 244, 0.6);
}

.field > span {
  line-height: 30px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.field input,
.field select,
.field textarea {
  width: 100%;
  min-width: 0;
}

.field-row {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  gap: 8px 14px;
}

.field-row > .field {
  flex: 1 1 200px;
  min-width: 0;
}

.field.secret-row {
  grid-template-columns: 80px minmax(0, 1fr) auto auto auto;
  align-items: center;
}

.flex1 {
  flex: 1 1 120px;
  min-width: 0;
}

.fields {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

input[type='text'],
input[type='datetime-local'],
input[type='number'],
input[type='password'],
textarea,
select {
  box-sizing: border-box;
  height: 30px;
  padding: 0 8px;
  border-radius: 7px;
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(255, 255, 255, 0.06);
  color: #e6edf7;
  font-size: 12px;
  line-height: 28px;
  outline: none;
}

textarea {
  height: auto;
  min-height: 54px;
  padding: 6px 8px;
  line-height: 1.45;
  resize: vertical;
}

select {
  padding: 0 6px;
  resize: none;
}

input:focus,
textarea:focus,
select:focus {
  border-color: rgba(79, 140, 255, 0.6);
}

select option {
  background: #131a26;
  color: #e6edf7;
}

.add-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
}

.add-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 10px 6px;
  border-radius: 9px;
  border: 1px dashed rgba(255, 255, 255, 0.16);
  background: transparent;
  color: rgba(226, 236, 250, 0.8);
  font-size: 11px;
  cursor: pointer;
}

.add-btn span {
  font-size: 16px;
}

.add-btn:hover {
  border-color: rgba(79, 140, 255, 0.55);
  background: rgba(79, 140, 255, 0.08);
}

.ghost-btn {
  padding: 5px 10px;
  border-radius: 7px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  background: transparent;
  color: #cfe0f8;
  font-size: 11px;
  cursor: pointer;
}

.ghost-btn:hover {
  background: rgba(255, 255, 255, 0.08);
}

.ghost-btn.wide {
  width: 100%;
  padding: 8px;
}

.mini-btn {
  width: 24px;
  height: 24px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 6px;
  border: none;
  background: rgba(255, 255, 255, 0.06);
  color: rgba(226, 236, 250, 0.7);
  font-size: 12px;
  cursor: pointer;
}

.mini-btn:hover {
  background: rgba(255, 255, 255, 0.14);
}

.mini-btn.danger:hover {
  background: rgba(255, 107, 107, 0.2);
  color: #ff9b9b;
}

.switch {
  position: relative;
  width: 34px;
  height: 19px;
  flex: 0 0 auto;
}

.switch input {
  position: absolute;
  opacity: 0;
  inset: 0;
  margin: 0;
  cursor: pointer;
}

.switch i {
  position: absolute;
  inset: 0;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.14);
  transition: background 0.2s;
  pointer-events: none;
}

.switch i::after {
  content: '';
  position: absolute;
  top: 2px;
  left: 2px;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: #e6edf7;
  transition: transform 0.2s;
}

.switch input:checked + i {
  background: #3b6fd4;
}

.switch input:checked + i::after {
  transform: translateX(15px);
}

.tip {
  margin: 2px 0 0;
  font-size: 11px;
  line-height: 1.6;
  color: rgba(190, 205, 226, 0.4);
}

.secret-row input {
  min-width: 120px;
}

.secret-state {
  flex: 0 0 auto;
  font-size: 10px;
  color: rgba(190, 205, 226, 0.4);
  white-space: nowrap;
}

.secret-state.saved {
  color: #7dd3a8;
}

.hint {
  margin: 2px 0 0;
  font-size: 10px;
  line-height: 1.5;
  color: rgba(190, 205, 226, 0.4);
}

.secret-message {
  margin: 0;
  font-size: 10px;
  color: #f7b267;
}
</style>
