// 通用（crates/settings/src/sections/general.rs）：Web 只保留可用部分——
// 启动与托盘 / 剪贴板监听 / 文件与协议关联 / 保持唤醒是桌面专属，不出现在 Web。

import { useT } from '../../../../i18n'
import { useAgent } from '../../../../lib/rpc'
import { Switch } from '../../../../ui'
import { HIDE_TASK_SOURCE_PREF } from '../../../downloads/model/viewPrefs'
import { PrefSwitchRow, SettingsPage, SettingsRow, SettingsSection, setPref, usePrefRaw } from '../../kit'
import { usePluginActivityEntries } from '../../../plugins/usePluginContributions'
import { isHidden } from '../../../../shell/chromeLayout'
import { setChromeItemHidden, useChromeLayout } from '../../../../shell/chromeStore'

/** `ui.show_sidebar_devices` 三态：未设置 = 有其他直连设备时自动显示；开关显示有效值。 */
function SidebarDevicesRow() {
  const t = useT()
  const raw = usePrefRaw('ui.show_sidebar_devices')
  const hasOtherDevices = useAgent((snapshot) => snapshot.linkedDevices.some((device) => !device.revoked), false)
  const checked = typeof raw === 'boolean' ? raw : hasOtherDevices
  return (
    <SettingsRow title={t('showSidebarDevice')} description={t('showSidebarDeviceDesc')} compact>
      <Switch checked={checked} onCheckedChange={(next) => setPref('ui.show_sidebar_devices', next)} aria-label={t('showSidebarDevice')} />
    </SettingsRow>
  )
}

export function GeneralSettings() {
  const t = useT()
  const pluginEntries = usePluginActivityEntries()
  const layout = useChromeLayout()
  return (
    <SettingsPage title={t('settingsCatGeneral')} description={t('settingsCatGeneralDesc')}>
      <SettingsSection title={t('settingsGroupSystem')}>
        <PrefSwitchRow prefKey="analytics_enabled" fallback titleKey="analyticsEnabled" descKey="analyticsEnabledDesc" />
      </SettingsSection>
      <SettingsSection title={t('sidebarVisibility')} subtitle={t('sidebarVisibilityDesc')}>
        <PrefSwitchRow prefKey="ui.show_sidebar_status" fallback titleKey="showSidebarStatus" descKey="showSidebarStatusDesc" />
        <PrefSwitchRow prefKey="ui.show_sidebar_queues" fallback titleKey="showSidebarQueues" descKey="showSidebarQueuesDesc" />
        <PrefSwitchRow prefKey="ui.show_sidebar_category" fallback titleKey="showSidebarCategory" descKey="showSidebarCategoryNestedDesc" />
        <SidebarDevicesRow />
      </SettingsSection>
      <SettingsSection title={t('taskListDisplay')}>
        <PrefSwitchRow prefKey={HIDE_TASK_SOURCE_PREF} fallback={false} titleKey="hideTaskSource" descKey="hideTaskSourceDesc" />
      </SettingsSection>
      <SettingsSection title={t('activityBarSection')} subtitle={t('activityBarSectionDesc')}>
        <PrefSwitchRow prefKey="ui.show_activity_webhooks" fallback titleKey="showActivityWebhooks" descKey="showActivityWebhooksDesc" />
        {pluginEntries.map((entry) => {
          const visible = !isHidden(layout, entry.id)
          return (
            <SettingsRow key={entry.id} title={entry.label} description={entry.pluginName} compact>
              <Switch checked={visible} onCheckedChange={(next) => setChromeItemHidden(entry.id, !next)} aria-label={entry.label} />
            </SettingsRow>
          )
        })}
      </SettingsSection>
    </SettingsPage>
  )
}
