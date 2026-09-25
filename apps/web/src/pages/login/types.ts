export type LoginStatusView = 'anonymous' | 'waiting' | 'authenticated' | 'expired'

export interface LoginPageViewModel {
  status: LoginStatusView
  qrImageUrl: string
}
