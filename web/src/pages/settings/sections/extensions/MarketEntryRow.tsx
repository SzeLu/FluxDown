// 市场条目行。

import { Info } from 'lucide-react'
import type { MarketEntryDto } from '../../../../lib/rpc'
import { useT } from '../../../../i18n'
import { Badge, Button } from '../../../../ui'
import { ExtLink, IconButton, ListRow } from './common'
import { detailFromMarket } from './detail'
import type { PluginDetail } from './detail'
import { riskOf, yankedLabelKey } from './logic'
import type { MarketAction } from './logic'
import { RiskBadge } from './PluginConsentDialog'

export function MarketEntryRow({
  entry,
  action,
  pending,
  installDisabled,
  installedYankedKey,
  onInstall,
  onShowDetail,
}: {
  entry: MarketEntryDto
  action: MarketAction
  pending: boolean
  installDisabled: boolean
  /** 已装版本被撤回时的标签键（已由 `yankedLabelKey` 解析）。 */
  installedYankedKey: string | null
  onInstall: () => void
  onShowDetail: (detail: PluginDetail) => void
}) {
  const t = useT()
  const yankedKey = yankedLabelKey(entry.yanked)
  return (
    <ListRow
      info={
        <>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="min-w-0 break-words text-sm font-medium text-foreground">{entry.name === '' ? entry.pluginId : entry.name}</span>
            <span className="tabular text-xs text-muted-foreground">v{entry.version}</span>
            {entry.author ? <span className="text-xs text-muted-foreground">{entry.author}</span> : null}
            {yankedKey ? <Badge tone="destructive">{t(yankedKey)}</Badge> : null}
            {installedYankedKey ? <Badge tone="destructive">{t('pluginInstalledVersionYanked', { label: t(installedYankedKey) })}</Badge> : null}
            <RiskBadge risk={riskOf(entry.permissions)} />
          </div>
          {entry.homepage ? <ExtLink href={entry.homepage} /> : null}
          {entry.description ? <div className="line-clamp-2 break-words text-xs text-muted-foreground">{entry.description}</div> : null}
        </>
      }
      actions={
        <>
          <IconButton icon={Info} label={t('pluginDetailDescription')} onClick={() => onShowDetail(detailFromMarket(entry))} />
          <Button variant="outline" loading={pending} disabled={action === 'installed' || action === 'unavailable' || installDisabled} onClick={onInstall}>
            {pending
              ? t(action === 'update' ? 'marketUpdatingButton' : 'marketInstallingButton')
              : t(
                  action === 'install'
                    ? 'marketInstallButton'
                    : action === 'update'
                      ? 'marketUpdateButton'
                      : action === 'installed'
                        ? 'marketInstalledButton'
                        : 'marketUnavailableButton',
                )}
          </Button>
        </>
      }
    />
  )
}
