import { describe, expect, test } from 'bun:test'
import { CHROME_CATALOG, getChromeCatalog, setPluginChromeSpecs, subscribeChromeCatalog } from './chromeCatalog'
import { normalizeLayout } from './chromeLayout'

describe('dynamic chrome catalog', () => {
  test('plugin specs append to railTop by default and keep stored positions', () => {
    let notified = 0
    const off = subscribeChromeCatalog(() => notified++)
    const spec = { id: 'plugin:a@x:dash', defaultZone: 'railTop' as const, families: ['rail', 'title'] as const }
    setPluginChromeSpecs([spec])
    setPluginChromeSpecs([spec])
    expect(notified).toBe(1)
    expect(getChromeCatalog().length).toBe(CHROME_CATALOG.length + 1)
    expect(normalizeLayout(null, getChromeCatalog()).railTop).toEqual(['downloads', 'webhooks', 'dht-radar', 'plugin:a@x:dash'])
    // 存储里把插件项放到标题栏，目录带着它时被找回
    const stored = { titleLeading: ['plugin:a@x:dash'] }
    expect(normalizeLayout(stored, getChromeCatalog()).titleLeading.includes('plugin:a@x:dash')).toBe(true)
    // 不能放进状态栏
    expect(normalizeLayout({ statusLeading: ['plugin:a@x:dash'] }, getChromeCatalog()).statusLeading.includes('plugin:a@x:dash')).toBe(false)
    setPluginChromeSpecs([])
    expect(getChromeCatalog().length).toBe(CHROME_CATALOG.length)
    off()
  })

  test('only downloads and settings are fixed; plugin specs stay hideable', () => {
    expect(CHROME_CATALOG.filter((spec) => spec.fixed).map((spec) => spec.id)).toEqual(['downloads', 'settings'])
    const spec = { id: 'plugin:a@x:dash', defaultZone: 'railTop' as const, families: ['rail', 'title'] as const }
    setPluginChromeSpecs([spec])
    const layout = normalizeLayout({ hidden: ['plugin:a@x:dash', 'downloads', 'settings', 'dht-radar'] }, getChromeCatalog())
    // 存储值没摆放 diskFree：默认隐藏条目按目录顺序加入。
    expect(layout.hidden).toEqual(['dht-radar', 'diskFree', 'plugin:a@x:dash'])
    setPluginChromeSpecs([])
  })
})

describe('static chrome catalog', () => {
  test('账户与 AI 助手入口已移除，版本条目仍在状态栏最右', () => {
    const ids = CHROME_CATALOG.map((spec) => spec.id)
    expect(ids.includes('assistant')).toBe(false)
    expect(ids.includes('assistantPanel')).toBe(false)
    expect(ids.includes('account')).toBe(false)
    const layout = normalizeLayout(null, CHROME_CATALOG)
    expect(layout.statusTrailing.at(-1)).toBe('appVersion')
  })

  test('旧布局里存的 assistant / account 条目被丢弃', () => {
    const layout = normalizeLayout({ railTop: ['downloads', 'assistant', 'dht-radar'], railBottom: ['account'] }, CHROME_CATALOG)
    expect(layout.railTop.includes('assistant')).toBe(false)
    expect(layout.railBottom.includes('account')).toBe(false)
  })
})
