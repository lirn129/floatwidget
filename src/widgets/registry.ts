import type { Component } from 'vue'
import ClockWidget from './ClockWidget.vue'
import CountdownWidget from './CountdownWidget.vue'
import SysinfoWidget from './SysinfoWidget.vue'
import HttpWidget from './HttpWidget.vue'
import RssWidget from './RssWidget.vue'
import PingWidget from './PingWidget.vue'
import DatabaseWidget from './DatabaseWidget.vue'
import ServerWidget from './ServerWidget.vue'
import type { WidgetType } from '../lib/config'

export interface WidgetDefinition {
  type: WidgetType
  name: string
  icon: string
  description: string
  component: Component
}

export const widgetRegistry: Record<WidgetType, WidgetDefinition> = {
  clock: {
    type: 'clock',
    name: '日期时间',
    icon: '🕒',
    description: '本地时间与日期，可关闭秒数',
    component: ClockWidget,
  },
  countdown: {
    type: 'countdown',
    name: '倒计时',
    icon: '⏳',
    description: '距离目标日期的天/时/分/秒',
    component: CountdownWidget,
  },
  sysinfo: {
    type: 'sysinfo',
    name: '系统监控',
    icon: '📈',
    description: 'CPU、内存、上下行网速',
    component: SysinfoWidget,
  },
  http: {
    type: 'http',
    name: 'HTTP 请求',
    icon: '🌐',
    description: '定时请求接口并用 JSON 路径取值',
    component: HttpWidget,
  },
  rss: {
    type: 'rss',
    name: 'RSS 订阅',
    icon: '📡',
    description: '拉取 RSS / Atom 最新条目',
    component: RssWidget,
  },
  ping: {
    type: 'ping',
    name: 'Ping',
    icon: '📶',
    description: 'TCP 连接延迟、丢包与历史曲线',
    component: PingWidget,
  },
  database: {
    type: 'database',
    name: '数据库',
    icon: '🗄️',
    description: '只读 SQL 查询（PostgreSQL / MySQL / SQLite）',
    component: DatabaseWidget,
  },
  server: {
    type: 'server',
    name: '服务器健康',
    icon: '🖥️',
    description: 'HTTP 探针 / SSH 命令输出',
    component: ServerWidget,
  },
}

export const widgetList: WidgetDefinition[] = Object.values(widgetRegistry)
