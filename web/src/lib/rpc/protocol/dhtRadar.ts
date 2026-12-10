// DHT 种子雷达 DTO（手写镜像 native/protocol/src/daemon.rs 的 DhtRadar*，wire 为 camelCase JSON）。
// 方法名见 method.ts；后端实现 native/daemon/src/dht_radar_rpc.rs。

/** `daemon.dht.radar.list` 参数。 */
export interface DhtRadarListParams {
  /** 匹配种子名（不区分大小写）或 infohash 前缀。 */
  query?: string
  /** `recent`（默认）/ `peers` / `size`。 */
  sort?: string
  offset?: number
  /** 默认 100，上限 500。 */
  limit?: number
  namedOnly?: boolean
  /** 只返回该语言（短码，见 {@link DhtRadarTagsDto.language}）。 */
  language?: string
  /** 只返回该内容类型（短码，见 {@link DhtRadarTagsDto.kind}）。 */
  kind?: string
}

/** 一条种子的离线识别结果（语言、类型与发布参数），短码与后端 `classify` 模块一一对应。 */
export interface DhtRadarTagsDto {
  /** `zh` / `ja` / `ko` / `ru` / `uk` / `en` / `es` / `fr` / `de` / `pt` / `pl` / `tr` /
   *  `vi` / `th` / `ar` / `he` / `el` / `hi` / `unknown`。 */
  language: string
  /** `movie` / `series` / `anime` / `music` / `software` / `game` / `ebook` / `course` /
   *  `pictures` / `unknown`。 */
  kind: string
  season?: number
  episode?: number
  year?: number
  /** `2160p` / `1080p` / `720p` / `480p` / `low`。 */
  resolution?: string
  /** `bluray` / `remux` / `web` / `hdtv` / `dvd` / `cam`。 */
  source?: string
  /** `h264` / `h265` / `av1` / `vp9` / `mpeg4`。 */
  codec?: string
  /** `dts` / `dolby` / `atmos` / `truehd` / `aac` / `flac` / `opus` / `mp3` / `pcm`。 */
  audio?: string
}

/** 雷达列表中的一条种子。 */
export interface DhtRadarItemDto {
  infoHash: string
  name?: string
  totalSize?: number
  fileCount?: number
  peers: number
  /** Unix 秒。 */
  firstSeen: number
  /** Unix 秒。 */
  lastSeen: number
  hasMetadata: boolean
  magnet: string
  /** 离线识别结果；旧版 daemon 不返回时按 `unknown` 处理。 */
  tags?: DhtRadarTagsDto
  /** 在线翻译得到的中文标题（未开启翻译或还没翻时为 `undefined`）。 */
  titleZh?: string
  /** 影视刮削结果；没刮削过时为 `undefined`。 */
  media?: DhtRadarMediaDto
}

export interface DhtRadarListDto {
  total: number
  items: DhtRadarItemDto[]
}

/** `daemon.dht.radar.stats` 结果。 */
export interface DhtRadarStatsDto {
  running: boolean
  port: number
  packetsReceived: number
  packetsSent: number
  queries: number
  responses: number
  nodes: number
  instances: number
  infohashes: number
  peers: number
  metadataOk: number
  metadataFailed: number
  /** 最近一次报文的 Unix 秒；0 = 还没收到。 */
  lastPacket: number
  saved: number
  torrents: number
  withMetadata: number
}

/** 雷达配置。 */
export interface DhtRadarConfigDto {
  enabled: boolean
  /** 0 = 系统分配。 */
  port: number
  capacity: number
  metadata: boolean
  nodes: number
  /** 0 = 关闭自动归档。 */
  archiveThreshold: number
  /** 是否已配置 TMDB API Key；Key 本身永不回传。 */
  tmdbKeySet: boolean
  /** TMDB 查不到时是否回退豆瓣页面解析。 */
  doubanFallback: boolean
}

/** `daemon.dht.radar.config.set` 参数；只提交需要修改的字段。 */
export interface DhtRadarSetConfigParams {
  enabled?: boolean
  port?: number
  capacity?: number
  metadata?: boolean
  nodes?: number
  archiveThreshold?: number
  /** 写-only：空串表示清除已保存的 TMDB Key。 */
  tmdbApiKey?: string
  doubanFallback?: boolean
}

/** `daemon.dht.radar.translate` 参数。 */
export interface DhtRadarScrapeParams {
  infoHash: string
}

/** 一条影视刮削结果。 */
export interface DhtRadarMediaDto {
  titleZh: string
  originalTitle: string
  year?: number
  mediaType: string
  overview: string
  source: string
  externalId: string
}

/** `daemon.dht.radar.scrape` 结果。 */
export interface DhtRadarScrapeDto {
  infoHash: string
  titleZh: string
  media: DhtRadarMediaDto
}

export interface DhtRadarClearDto {
  removed: number
}

export interface DhtRadarExportDto {
  count: number
  text: string
}

export interface DhtRadarImportParams {
  text: string
}

export interface DhtRadarImportDto {
  imported: number
  skipped: number
  invalid: number
}
