import { login } from './controls';
import { scroll, type PageInput, type Snapshot } from '../../contracts/sections';
export function Login(p: PageInput, s: Snapshot) {
  const data = s.login ?? { status: '', sessionExpired: false, pending: false, hasQr: false };
  const form = login({
    ...data,
    type: 'login',
    authenticated: s.authenticated,
    loading: p.loading,
  });
  if (form.signed) return scroll({ kind: 'signedAccount', links: form.links });
  return scroll({
    kind: 'loginQr',
    form: { ...form, title: '登录', hint: '使用哔哩哔哩 App 扫码登录', width: 384 },
  });
}
