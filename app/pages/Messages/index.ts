import {
  scroll,
  template,
  type PageInput,
  type Plan,
  type Snapshot,
} from '../../contracts/sections';

export {
  mountMessagesPage,
  type MessagesPageAddress,
  type MessagesPageContext,
  type MountedMessagesPage,
} from './view';
export { messagePrompt as model } from './model';

export function Messages(_input: PageInput, _state: Snapshot): Plan {
  return { ...scroll(), [template]: () => null };
}
