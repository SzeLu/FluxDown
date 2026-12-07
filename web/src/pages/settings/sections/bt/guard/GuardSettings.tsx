// 设置 › BT › 防吸血：总开关与状态、今日统计、检测规则、客户端规则、阈值、处置、豁免、过滤文件订阅。

import { useState } from 'react'
import { byteUnit, useFileSizeUnits } from '../../../../../lib/fileSizeUnits'
import { useT } from '../../../../../i18n'
import type { BtGuardFilterSourceDto, BtGuardStateDto } from '../../../../../lib/rpc'
import { rpc } from '../../../../../lib/rpc'
import { toastRpcError } from '../../../../../lib/rpcToast'
import { formatBytes } from '../../../../downloads/model/task'
import { Button } from '../../../../../ui'
import { DaemonEnumRow, DaemonNumberRow, DaemonSwitchRow, SettingsCustomRow, SettingsSection, useDaemonBool } from '../../../kit'
import { ListEditorRow } from '../../subscription'
import { formatUnix } from '../../subscription/listFormat'
import { useGuardState } from './useGuard'
import type { GuardStateResult } from './useGuard'
import { ClientRulesSection } from './ClientRulesSection'

const RULES = [
  { key: 'bt_guard_rule_excessive', title: 'btGuardRuleExcessive', desc: 'btGuardRuleExcessiveDesc' },
  { key: 'bt_guard_rule_rerequest', title: 'btGuardRuleRerequest', desc: 'btGuardRuleRerequestDesc' },
  { key: 'bt_guard_rule_rewind', title: 'btGuardRuleRewind', desc: 'btGuardRuleRewindDesc' },
  { key: 'bt_guard_rule_lag', title: 'btGuardRuleLag', desc: 'btGuardRuleLagDesc' },
  { key: 'bt_guard_rule_fingerprint', title: 'btGuardRuleFingerprint', desc: 'btGuardRuleFingerprintDesc' },
] as const

function LoadFailed({ message, onReload }: { message: string; onReload: () => void }) {
  const t = useT()
  return (
    <SettingsCustomRow className="flex items-center justify-between gap-3">
      <span role="alert" className="min-w-0 flex-1 text-xs text-destructive">
        {t('btGuardLoadFailed')}: {message}
      </span>
      <Button variant="outline" onClick={onReload}>
        {t('btGuardReload')}
      </Button>
    </SettingsCustomRow>
  )
}

function GeneralSection({ guard }: { guard: GuardStateResult }) {
  const t = useT()
  const { data, error, reload } = guard
  const enabled = useDaemonBool('bt_guard_enabled')
  const status = !enabled ? t('btGuardStatusDisabled') : data ? (data.sessionActive ? t('btGuardSessionOn') : t('btGuardSessionOff')) : t('btGuardLoading')
  return (
    <SettingsSection title={t('btGuardSectionGeneral')}>
      <DaemonSwitchRow configKey="bt_guard_enabled" titleKey="btGuardEnabled" descKey="btGuardEnabledDesc" />
      <SettingsCustomRow className="flex items-center justify-between gap-3">
        <span className="min-w-0 flex-1 text-xs text-muted-foreground">{status}</span>
        {data !== null ? (
          <Button
            variant="outline"
            onClick={() => {
              reload()
            }}
          >
            {t('btGuardReload')}
          </Button>
        ) : null}
      </SettingsCustomRow>
      {error !== null && data === null ? <LoadFailed message={error} onReload={reload} /> : null}
    </SettingsSection>
  )
}

function StatCell({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <span className="tabular text-title font-semibold text-foreground">{value}</span>
      <span className="truncate text-xs text-muted-foreground">{label}</span>
    </div>
  )
}

function StatsSection({ data }: { data: BtGuardStateDto | null }) {
  const units = useFileSizeUnits()
  const t = useT()
  if (data === null) return null
  const { stats, counts } = data
  return (
    <SettingsSection title={t('btGuardSectionStats')}>
      <SettingsCustomRow>
        <div className="grid grid-cols-2 gap-4 desktop:grid-cols-4">
          <StatCell label={t('btGuardStatObserved')} value={String(stats.todayObserved)} />
          <StatCell label={t('btGuardStatEnforced')} value={String(stats.todayEnforced)} />
          <StatCell label={t('btGuardStatBlocked')} value={String(stats.todayBlockedConnections)} />
          <StatCell label={t('btGuardStatRefusedBytes')} value={formatBytes(stats.todayRefusedBytes, units)} />
        </div>
      </SettingsCustomRow>
      <SettingsCustomRow>
        <span className="text-xs text-muted-foreground">{t('btGuardCountsSummary', { ...counts })}</span>
      </SettingsCustomRow>
    </SettingsSection>
  )
}

function RulesSection({ disabled }: { disabled: boolean }) {
  const t = useT()
  return (
    <SettingsSection title={t('btGuardSectionRules')} subtitle={t('btGuardSectionRulesDesc')}>
      {RULES.map((rule) => (
        <DaemonEnumRow key={rule.key} configKey={rule.key} titleKey={rule.title} descKey={rule.desc} labelPrefix="btGuardMode" disabled={disabled} />
      ))}
    </SettingsSection>
  )
}

function ThresholdsSection({ disabled }: { disabled: boolean }) {
  const units = useFileSizeUnits()
  const t = useT()
  return (
    <SettingsSection title={t('btGuardSectionThresholds')}>
      <DaemonNumberRow configKey="bt_guard_excess_ratio_pct" titleKey="btGuardExcessRatio" descKey="btGuardExcessRatioDesc" unit={t('btGuardUnitPercent')} disabled={disabled} />
      <DaemonNumberRow configKey="bt_guard_min_torrent_mib" titleKey="btGuardMinTorrent" descKey="btGuardMinTorrentDesc" unit={byteUnit(2, units)} disabled={disabled} />
      <DaemonNumberRow configKey="bt_guard_rewind_tolerance_pct" titleKey="btGuardRewindTolerance" descKey="btGuardRewindToleranceDesc" unit={t('btGuardUnitPercent')} disabled={disabled} />
      <DaemonNumberRow configKey="bt_guard_ipv6_prefix" titleKey="btGuardIpv6Prefix" descKey="btGuardIpv6PrefixDesc" disabled={disabled} />
    </SettingsSection>
  )
}

function ActionsSection({ disabled }: { disabled: boolean }) {
  const units = useFileSizeUnits()
  const t = useT()
  return (
    <SettingsSection title={t('btGuardSectionActions')}>
      <DaemonNumberRow configKey="bt_guard_throttle_kib" titleKey="btGuardThrottleKib" descKey="btGuardThrottleKibDesc" unit={`${byteUnit(1, units)}/s`} disabled={disabled} />
      <DaemonNumberRow configKey="bt_guard_ban_base_hours" titleKey="btGuardBanBaseHours" descKey="btGuardBanBaseHoursDesc" unit={t('timeUnitHours')} disabled={disabled} />
      <DaemonNumberRow configKey="bt_guard_ban_max_days" titleKey="btGuardBanMaxDays" unit={t('timeUnitDays')} disabled={disabled} />
      <DaemonEnumRow
        configKey="bt_guard_downloading_max_action"
        titleKey="btGuardDownloadingMaxAction"
        descKey="btGuardDownloadingMaxActionDesc"
        labelPrefix="btGuardDownloadingAction"
        disabled={disabled}
      />
    </SettingsSection>
  )
}

function ExemptionsSection({ disabled }: { disabled: boolean }) {
  const t = useT()
  return (
    <SettingsSection title={t('btGuardSectionExemptions')}>
      <DaemonSwitchRow configKey="bt_guard_skip_private" titleKey="btGuardSkipPrivate" descKey="btGuardSkipPrivateDesc" disabled={disabled} />
      <DaemonSwitchRow configKey="bt_guard_skip_lan" titleKey="btGuardSkipLan" descKey="btGuardSkipLanDesc" disabled={disabled} />
    </SettingsSection>
  )
}


function FilterSourceLine({ source }: { source: BtGuardFilterSourceDto }) {
  const t = useT()
  const detail = source.ok
    ? `${t('btGuardFilterEntries', { n: source.entries })} · ${source.updatedAt > 0 ? t('btGuardFilterUpdatedAt', { time: formatUnix(source.updatedAt) }) : t('btGuardFilterNeverUpdated')}`
    : t('btGuardFilterFailed', { error: source.error ?? '' })
  return (
    <li className="flex min-w-0 flex-col gap-0.5 py-1.5">
      <span title={source.url} className="truncate font-mono text-xs text-foreground">
        {source.url}
      </span>
      <span title={detail} className={source.ok ? 'line-clamp-3 break-words text-xs text-muted-foreground' : 'line-clamp-3 break-words text-xs text-destructive'}>
        {detail}
      </span>
    </li>
  )
}

function FilterSection({ guard, disabled }: { guard: GuardStateResult; disabled: boolean }) {
  const t = useT()
  const [busy, setBusy] = useState(false)
  const sources = guard.data?.filterSources ?? []
  const refresh = async () => {
    setBusy(true)
    try {
      const result = await rpc.daemon.bt.guard.filterSourcesRefresh()
      guard.patch((prev) => ({ ...prev, filterSources: result.sources }))
      guard.reload()
    } catch (error) {
      toastRpcError(error)
    } finally {
      setBusy(false)
    }
  }
  return (
    <SettingsSection title={t('btGuardSectionFilter')}>
      <ListEditorRow
        configKey="bt_guard_filter_urls"
        titleKey="btGuardFilterUrls"
        descKey="btGuardFilterUrlsDesc"
        placeholderKey="btGuardFilterUrlsPlaceholder"
        format="lines"
        disabled={disabled}
      />
      <SettingsCustomRow className="flex flex-col gap-2">
        <div className="flex items-center justify-between gap-3">
          {sources.length === 0 ? <span className="text-xs text-muted-foreground">{t('btGuardFilterEmpty')}</span> : <span />}
          <Button variant="outline" loading={busy} disabled={busy || disabled} onClick={() => void refresh()} className="shrink-0">
            {busy ? t('btGuardFilterRefreshing') : t('btGuardFilterRefresh')}
          </Button>
        </div>
        {sources.length > 0 ? <ul className="flex flex-col divide-y divide-hairline">{sources.map((source) => <FilterSourceLine key={source.url} source={source} />)}</ul> : null}
      </SettingsCustomRow>
    </SettingsSection>
  )
}

export function GuardSettingsTab() {
  const guard = useGuardState()
  const enabled = useDaemonBool('bt_guard_enabled')
  const off = !enabled
  return (
    <>
      <GeneralSection guard={guard} />
      <StatsSection data={guard.data} />
      <RulesSection disabled={off} />
      <ClientRulesSection data={guard.data} disabled={off} />
      <ThresholdsSection disabled={off} />
      <ActionsSection disabled={off} />
      <ExemptionsSection disabled={off} />
      <FilterSection guard={guard} disabled={off} />
    </>
  )
}
