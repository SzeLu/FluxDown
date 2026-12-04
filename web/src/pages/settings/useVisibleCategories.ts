// 设置分类注册表（顺序与图标对齐 GPUI `crates/settings/src/view.rs` 的 build_pages）。
// 后续「设置页」agent：为每个分类提供真实的 `Component`（替换 `SettingsCategoryStub`）。
// 路由 `/settings/$category` 的 `$category` 即这里的 `id`。

import { useAgentSnapshot } from '../../lib/rpc'
import { SETTINGS_CATEGORIES } from './categories'
import type { SettingsCategory } from './categories'

/** `ready=false` 表示快照尚未到达，不能据此判定隐藏（避免直达链接被误重定向）。 */
export function useVisibleCategories(): { ready: boolean; categories: readonly SettingsCategory[] } {
  const snapshot = useAgentSnapshot()
  return { ready: snapshot !== null, categories: SETTINGS_CATEGORIES }
}
