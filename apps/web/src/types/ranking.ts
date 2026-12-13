import type { VideoCardModel } from '@/types/app'

export type RankingBoardId =
  | 'popular'
  | 'weekly'
  | 'precious'
  | 'rank_all'
  | 'rank_anime'
  | 'rank_music'
  | 'rank_game'
  | 'rank_knowledge'
  | 'rank_tech'
  | 'rank_life'
  | 'rank_food'
  | 'rank_kichiku'
  | 'rank_cinephile'
  | 'rank_doc'

export interface RankingBoardOption {
  readonly id: RankingBoardId
  readonly label: string
  readonly group: 'featured' | 'partition'
  readonly rid?: number
}

export const RANKING_BOARDS: readonly RankingBoardOption[] = Object.freeze([
  { id: 'popular', label: '全站热门', group: 'featured' },
  { id: 'weekly', label: '每周必看', group: 'featured' },
  { id: 'precious', label: '入站必刷', group: 'featured' },
  { id: 'rank_all', label: '全站榜', group: 'featured', rid: 0 },
  { id: 'rank_anime', label: '动画', group: 'partition', rid: 1 },
  { id: 'rank_music', label: '音乐', group: 'partition', rid: 3 },
  { id: 'rank_game', label: '游戏', group: 'partition', rid: 4 },
  { id: 'rank_knowledge', label: '知识', group: 'partition', rid: 36 },
  { id: 'rank_tech', label: '科技', group: 'partition', rid: 188 },
  { id: 'rank_life', label: '生活', group: 'partition', rid: 160 },
  { id: 'rank_food', label: '美食', group: 'partition', rid: 211 },
  { id: 'rank_kichiku', label: '鬼畜', group: 'partition', rid: 119 },
  { id: 'rank_cinephile', label: '影视', group: 'partition', rid: 181 },
  { id: 'rank_doc', label: '纪录片', group: 'partition', rid: 177 },
])

export const RANKING_BOARD_IDS = new Set<RankingBoardId>(RANKING_BOARDS.map((b) => b.id))

export interface RankingFeedPageModel {
  board: RankingBoardId
  items: VideoCardModel[]
  page: number
  hasMore: boolean
  chartLabel?: string
}

export interface WeeklySeriesIssue {
  number: number
  subject: string
  name: string
  label: string
}
