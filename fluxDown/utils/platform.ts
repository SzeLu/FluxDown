/**
 * 浏览器能力探测：部分浏览器缺少 downloads / commands / contextMenus 等可选命名空间，
 * 调用方据此裁剪依赖这些 API 的入口。
 */
import { browser } from "wxt/browser";

/** 浏览器是否提供 downloads API。 */
export function hasDownloadsApi(): boolean {
  return "downloads" in browser && browser.downloads !== undefined;
}

/** 浏览器是否提供 commands API。 */
export function hasCommandsApi(): boolean {
  return "commands" in browser && browser.commands !== undefined;
}

/** 浏览器是否提供右键菜单 API。 */
export function hasContextMenusApi(): boolean {
  return "contextMenus" in browser && browser.contextMenus !== undefined;
}
