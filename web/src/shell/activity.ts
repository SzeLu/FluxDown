// 活动入口注册表：路由条目的 id、文案键、图标与可选入口偏好键；数组顺序也是移动端底部标签栏的顺序。
// 桌面端条目放在标题栏 / 活动栏 / 状态栏的哪个区域由 chromeCatalog（默认区域与可放置的族）与用户布局决定，不在此处；
// 可选入口偏好缺省视为显示。

import { BellRing, Download, Rss, Settings, Wifi } from 'lucide-react'
import type { LucideIcon } from 'lucide-react'

/** 内置入口 id 之外还有插件活动页（`plugin:<identity>:<viewId>`），故放宽为 string。 */
export type ActivityId = string

export interface ActivityEntry {
  id: ActivityId
  labelKey: string
  icon: LucideIcon
  /** 路由条目的目标路径。 */
  to?: '/' | '/rss' | '/webhooks' | '/dht-radar' | '/settings'
  /** 可选入口的可见性偏好键；undefined = 固定显示。偏好关闭后无论条目被摆在哪个区域都不显示。 */
  prefKey?: string
}

export const ACTIVITY_ENTRIES: readonly ActivityEntry[] = [
  { id: 'downloads', labelKey: 'mobileNavDownloads', icon: Download, to: '/' },
  { id: 'rss', labelKey: 'sidebarRss', icon: Rss, to: '/rss', prefKey: 'ui.show_activity_rss' },
  { id: 'webhooks', labelKey: 'pushNavTitle', icon: BellRing, to: '/webhooks', prefKey: 'ui.show_activity_webhooks' },
  { id: 'dht-radar', labelKey: 'dhtRadarTitle', icon: Wifi, to: '/dht-radar', prefKey: 'ui.show_activity_dht_radar' },
  { id: 'settings', labelKey: 'settings', icon: Settings, to: '/settings' },
]

/** 当前路径是否命中该条目（Downloads 精确匹配 `/`，其余前缀匹配）。 */
export function isActivityActive(entry: ActivityEntry, pathname: string): boolean {
  if (!entry.to) return false
  if (entry.to === '/') return pathname === '/'
  return pathname === entry.to || pathname.startsWith(`${entry.to}/`)
}
