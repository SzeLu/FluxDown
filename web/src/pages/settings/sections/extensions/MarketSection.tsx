// 插件市场：`daemon.plugin.marketList` 拉取索引，前端关键字过滤 + 分页展开，`marketInstall` 安装。

import { CircleAlert, Package, Search } from 'lucide-react'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useT } from '../../../../i18n'
import { RpcError, rpc } from '../../../../lib/rpc'
import type { InstalledPlugin, MarketEntryDto, PluginDto } from '../../../../lib/rpc'
import { Button, EmptyState, Icon, Select, Spinner } from '../../../../ui'
import { BlockTitle, ListCard, MarketSearchInput } from './common'
import type { PluginDetail } from './detail'
import { extensionErrorText } from './errors'
import {
  MARKET_PAGE_SIZE,
  arrangeMarket,
  filterMarket,
  installedVersionYanked,
  latestPerPlugin,
  marketAction,
  marketNeedsLoad,
  pageOf,
  yankedLabelKey,
} from './logic'
import type { ConsentSet, MarketLoadState, MarketSort } from './logic'
import { MarketEntryRow } from './MarketEntryRow'
import { useMarketInstall } from './useMarketInstall'

interface MarketState {
  loading: boolean
  error: string | null
  entries: MarketEntryDto[]
}

export function MarketSection({
  stale,
  active,
  plugins,
  onInstalled,
  onInstallFailed,
  onShowDetail,
}: {
  stale: boolean
  /** 插件页当前可见（组件页隐藏时为 false）；进入时检查目录是否过期。 */
  active: boolean
  plugins: readonly PluginDto[]
  onInstalled: (result: InstalledPlugin, confirmed: ConsentSet | null, updating: boolean) => void | Promise<void>
  onInstallFailed: (error: unknown) => void
  onShowDetail: (detail: PluginDetail) => void
}) {
  const t = useT()
  const [market, setMarket] = useState<MarketState>({ loading: false, error: null, entries: [] })
  const [query, setQuery] = useState('')
  const [limit, setLimit] = useState(MARKET_PAGE_SIZE)
  const loadState = useRef<MarketLoadState>({ requested: false, retryOnReconnect: false, failed: false, loadedAt: null })
  const inflight = useRef<Promise<void> | null>(null)
  const [sort, setSort] = useState<MarketSort>('default')

  const fetchCatalog = async () => {
    loadState.current = { ...loadState.current, requested: true, retryOnReconnect: false, failed: false }
    setMarket((current) => ({ ...current, loading: true, error: null }))
    try {
      const entries = await rpc.daemon.plugin.marketList()
      loadState.current = { ...loadState.current, failed: false, loadedAt: Date.now() }
      setMarket({ loading: false, error: null, entries })
    } catch (error) {
      // 断连 / 超时类失败：连接恢复后自动重试一次；其他失败保持手动刷新。
      const transport = error instanceof RpcError && (error.appCode === 'unavailable' || error.appCode === 'timeout')
      loadState.current = { ...loadState.current, failed: true, retryOnReconnect: transport }
      setMarket((current) => ({ ...current, loading: false, error: extensionErrorText(t, error) }))
    }
  }
  /** 同一时刻只有一个目录请求：在途时复用其 Promise。 */
  const load = (): Promise<void> => {
    inflight.current ??= fetchCatalog().finally(() => {
      inflight.current = null
    })
    return inflight.current
  }
  const loadRef = useRef(load)
  loadRef.current = load

  // 进入插件页（含从组件页切回）且连接就绪时按需拉取：从未请求、断连失败待重试、或目录已超过
  // `MARKET_MAX_AGE_MS`（与 GPUI `ensure_market_loaded` 一致）；在途请求不重复发起。
  useEffect(() => {
    if (!active || stale || inflight.current !== null) return
    if (marketNeedsLoad(loadState.current, Date.now())) void loadRef.current()
  }, [active, stale])

  // 用户确认的版本已不是最新：刷新目录，让下一次点击按新版本重新确认权限。
  const { pending, install, dialog } = useMarketInstall({
    run: (entry) => rpc.daemon.plugin.marketInstall({ pluginId: entry.pluginId, version: entry.version }),
    onInstalled,
    onInstallFailed,
    reloadCatalog: load,
  })

  const installedById = useMemo(() => new Map(plugins.map((plugin) => [plugin.identity, plugin])), [plugins])
  const filtered = useMemo(
    () => arrangeMarket(filterMarket(latestPerPlugin(market.entries), query), sort),
    [market.entries, query, sort],
  )
  const { visible, remaining } = pageOf(filtered, limit)

  let body
  if (market.loading && market.entries.length === 0) {
    body = (
      <div className="flex items-center gap-2 py-3 text-xs text-muted-foreground">
        <Spinner size="md" />
        {t('pluginCommonLoading')}
      </div>
    )
  } else if (market.error) {
    body = (
      <div className="flex items-start gap-2 text-xs text-muted-foreground">
        <Icon icon={CircleAlert} size="md" className="mt-0.5 text-destructive" />
        <span className="min-w-0 flex-1 break-words">{t('marketLoadFailed', { message: market.error })}</span>
      </div>
    )
  } else if (market.entries.length === 0) {
    body = <EmptyState icon={Package} title={t('marketEmpty')} />
  } else {
    body = (
      <>
        <MarketSearchInput
          value={query}
          onChange={(next) => {
            setQuery(next)
            setLimit(MARKET_PAGE_SIZE)
          }}
        />
        <div className="flex flex-wrap items-center gap-2">
          <div className="w-44">
            <Select<MarketSort>
              value={sort}
              aria-label={t('marketSortLabel')}
              options={[
                { value: 'default', label: t('marketSortDefault') },
                { value: 'newest', label: t('marketSortNewest') },
              ]}
              onValueChange={(next) => {
                setSort(next)
                setLimit(MARKET_PAGE_SIZE)
              }}
            />
          </div>
        </div>
        {filtered.length === 0 ? (
          <EmptyState icon={Search} title={t('marketSearchNoResult')} />
        ) : (
          <ListCard>
            {visible.map((entry) => {
              const installedPlugin = installedById.get(entry.pluginId)
              const installedYanked = installedPlugin ? installedVersionYanked(market.entries, installedPlugin) : null
              return (
                <MarketEntryRow
                  key={entry.pluginId}
                  entry={entry}
                  action={marketAction(entry, installedPlugin)}
                  pending={pending.has(entry.pluginId)}
                  installDisabled={stale}
                  installedYankedKey={installedYanked ? yankedLabelKey(installedYanked) : null}
                  onInstall={() => void install(entry, installedPlugin)}
                  onShowDetail={onShowDetail}
                />
              )
            })}
          </ListCard>
        )}
        {remaining > 0 ? (
          <div className="flex justify-center">
            <Button variant="ghost" onClick={() => setLimit((current) => current + MARKET_PAGE_SIZE)}>
              {t('marketShowMore', { count: remaining })}
            </Button>
          </div>
        ) : null}
      </>
    )
  }

  return (
    <section className="flex w-full flex-col gap-2 pt-4">
      <BlockTitle
        title={t('marketSectionTitle')}
        description={t('marketSectionDesc')}
        trailing={
          <Button
            variant="ghost"
            loading={market.loading}
            disabled={stale}
            onClick={() => void load()}
          >
            {t('marketRefreshTooltip')}
          </Button>
        }
      />
      {body}
      {dialog}
    </section>
  )
}
