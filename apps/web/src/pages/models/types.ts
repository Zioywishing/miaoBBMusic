export interface ModelItemView {
  modelId: string
  label: string
  version: string
  sizeLabel: string
  status: 'available' | 'installing' | 'verifying' | 'installed' | 'failed'
  progress: number
  progressLabel: string
  progressStyle: string
  active: boolean
  description: string
  sourceLabel: string
  recommended: boolean
}
