// DHT 种子雷达设置（GPUI `crates/settings/src/sections/dht_radar.rs`）。
// 配置走专用 RPC `daemon.dht.radar.config{,.set}`，不并入通用 daemon config。

import { useCallback, useEffect, useState } from 'react'
import { useT } from '../../../../i18n'
import { rpc } from '../../../../lib/rpc'
import type { DhtRadarConfigDto, DhtRadarSetConfigParams } from '../../../../lib/rpc'
import { Switch, toast } from '../../../../ui'
import { NumberField, SettingsPage, SettingsRow, SettingsSection } from '../../kit'

const EMPTY: DhtRadarConfigDto = {
  enabled: false,
  port: 0,
  capacity: 0,
  metadata: false,
  nodes: 0,
  archiveThreshold: 0,
}

export function DhtRadarSettings() {
  const t = useT()
  const [config, setConfig] = useState<DhtRadarConfigDto>(EMPTY)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    let alive = true
    void rpc.daemon.dhtRadar
      .config()
      .then((next) => {
        if (alive) setConfig(next)
      })
      .catch(() => {
        // 读取失败时保持默认值；设置页顶部已有连接只读提示。
      })
    return () => {
      alive = false
    }
  }, [])

  const patch = useCallback(
    async (params: DhtRadarSetConfigParams) => {
      setBusy(true)
      try {
        setConfig(await rpc.daemon.dhtRadar.setConfig(params))
        return true
      } catch {
        toast.error(t('dhtRadarActionFailed'))
        return false
      } finally {
        setBusy(false)
      }
    },
    [t],
  )

  return (
    <SettingsPage title={t('settingsCatDhtRadar')} description={t('settingsCatDhtRadarDesc')}>
      <SettingsSection title={t('dhtRadarSettingsGroupCollection')}>
        <SettingsRow title={t('dhtRadarEnable')} description={t('dhtRadarEnableDesc')} compact>
          <Switch
            checked={config.enabled}
            disabled={busy}
            aria-label={t('dhtRadarEnable')}
            onCheckedChange={(value) => void patch({ enabled: value })}
          />
        </SettingsRow>
        <SettingsRow title={t('dhtRadarPort')} description={t('dhtRadarPortDesc')}>
          <NumberField
            value={config.port}
            min={0}
            max={65535}
            disabled={busy}
            aria-label={t('dhtRadarPort')}
            onCommit={(value) => void patch({ port: value })}
          />
        </SettingsRow>
        <SettingsRow title={t('dhtRadarNodes')} description={t('dhtRadarNodesDesc')}>
          <NumberField
            value={config.nodes}
            min={1}
            max={1024}
            disabled={busy}
            aria-label={t('dhtRadarNodes')}
            onCommit={(value) => void patch({ nodes: value })}
          />
        </SettingsRow>
        <SettingsRow title={t('dhtRadarCapacity')} description={t('dhtRadarCapacityDesc')}>
          <NumberField
            value={config.capacity}
            min={16}
            max={100000}
            disabled={busy}
            aria-label={t('dhtRadarCapacity')}
            onCommit={(value) => void patch({ capacity: value })}
          />
        </SettingsRow>
        <SettingsRow title={t('dhtRadarArchiveLimitLabel')} description={t('dhtRadarArchiveLimitDesc')}>
          <NumberField
            value={config.archiveThreshold}
            min={0}
            max={1000000}
            disabled={busy}
            aria-label={t('dhtRadarArchiveLimitLabel')}
            onCommit={(value) => void patch({ archiveThreshold: value })}
          />
        </SettingsRow>
        <SettingsRow title={t('dhtRadarWithMetadata')} description={t('dhtRadarMetadataDesc')} compact>
          <Switch
            checked={config.metadata}
            disabled={busy}
            aria-label={t('dhtRadarWithMetadata')}
            onCheckedChange={(value) => void patch({ metadata: value })}
          />
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
