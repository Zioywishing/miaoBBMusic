import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountLoginPage,
  type LoginPageAddress,
  type LoginPageContext,
  type MountedLoginPage,
} from './view';

export function Login(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
