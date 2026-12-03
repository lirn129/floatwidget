import type { WidgetType } from './config'

export interface LayoutMoved {
  id: string
  x: number
  y: number
}

export interface LayoutResized {
  id: string
  width: number
  height: number
}

export interface WidgetRuntime {
  id: string
  type: WidgetType
  options: Record<string, unknown>
}

export interface WidgetSyncPayload {
  widget: WidgetRuntime
  opacity: number
  locked: boolean
}
