/**
 * 扩展页面（popup / options / 侧边栏）的能力开关。
 *
 * 本机桌面 App 通道（NMH）按可用处理；只有浏览器自带 API 的存在性需要运行时判断
 * （commands / contextMenus）。内容脚本拿不到 `runtime.getPlatformInfo`，那边按
 * `(pointer: coarse)` 媒体查询适配触屏，不用本 hook。
 */
import { hasCommandsApi, hasContextMenusApi } from "@/utils/platform";

export interface PlatformFeatures {
  /** 平台探测已完成。 */
  ready: boolean;
  /** 本机桌面 App 通道（NMH）可用。 */
  desktopApp: boolean;
  /** 浏览器有快捷键 API。 */
  shortcuts: boolean;
  /** 浏览器有右键菜单 API。 */
  contextMenus: boolean;
}

export function usePlatform(): PlatformFeatures {
  return {
    ready: true,
    desktopApp: true,
    shortcuts: hasCommandsApi(),
    contextMenus: hasContextMenusApi(),
  };
}
