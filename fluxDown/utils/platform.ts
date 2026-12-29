/**
 * 浏览器能力探测：部分浏览器缺少 downloads / commands / contextMenus 等可选命名空间，
 * 调用方据此裁剪依赖这些 API 的入口。
 */
import { browser } from "wxt/browser";

/** 浏览器是否提供 downloads API。 */
export function hasDownloadsApi(): boolean {
  return "downloads" in browser && browser.downloads !== undefined;
}

interface DownloadUiApi {
  setUiOptions?: (options: { enabled: boolean }) => Promise<void>;
  setShelfEnabled?: (enabled: boolean) => void;
}

/** Chromium 的下载界面控制接口；Firefox 等不提供。 */
export function downloadUiApi(): DownloadUiApi | undefined {
  if (!hasDownloadsApi()) return undefined;
  const api = browser.downloads as DownloadUiApi;
  return typeof api.setUiOptions === "function" || typeof api.setShelfEnabled === "function" ? api : undefined;
}

/** 浏览器是否提供 commands API。 */
export function hasCommandsApi(): boolean {
  return "commands" in browser && browser.commands !== undefined;
}

/** 浏览器是否提供右键菜单 API。 */
export function hasContextMenusApi(): boolean {
  return "contextMenus" in browser && browser.contextMenus !== undefined;
}
