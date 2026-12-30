import { Show } from '@lim/signals-runtime';
import { template, type WidgetTree } from '../../contracts/sections';

function Channel(tree: WidgetTree) {
  const has = (kind: string) => tree.items().some((item) => item.kind === kind);
  return Show({
    when: () => tree.plan().surface === 'stream',
    children: () => tree.group(tree.named('roomStage'), tree.named('roomChat')),
    fallback: () =>
      tree.group(
        tree.named('liveTabs'),
        tree.named('gap'),
        Show({
          when: () => has('liveGate'),
          children: () => tree.named('liveGate'),
          fallback: () =>
            tree.group(
              Show({ when: () => has('liveAreas'), children: () => tree.named('liveAreas') }),
              tree.named('liveRooms'),
            ),
        }),
      ),
  });
}
import { disclosures } from '../../features/community/disclosure';
import {
  scroll,
  type PageInput,
  type Snapshot,
  type Plan,
  type Row,
} from '../../contracts/sections';
import { splitPlayer } from '../../layouts/PlayerLayout';
import { numberKey } from '../../router/routes';
import { areaStrip } from '../../features/community/live';
export function Live(p: PageInput, s: Snapshot): Plan {
  const data = s.community;
  if (numberKey(p.params?.roomId) !== '0' || data?.hasRoom) {
    const { box, wide, side } = splitPlayer(p, true);
    const online = data?.online === true;
    return {
      [template]: Channel,
      surface: 'stream',
      rows: [
        {
          kind: 'roomStage',
          box,
          safe: !wide,
          online,
          back: !(online && data.controls),
          offline: '当前主播未开播',
          refresh: '刷新状态',
          author: '前往主播空间',
        },
        { kind: 'roomChat', box: side, online },
      ],
    };
  }
  const rows: Row[] = [{ kind: 'liveTabs' }, { kind: 'gap', height: 12 }];
  const followed = p.params?.tab === 'followed';
  if (followed && !s.authenticated) rows.push({ kind: 'liveGate' });
  else {
    if (!followed) rows.push({ kind: 'liveAreas', strip: areaStrip(data?.areas) });
    rows.push({ kind: 'liveRooms' });
  }
  return { ...scroll(...rows), [template]: Channel };
}
export function model({ params }: import('../../router/routes').Route) {
  return numberKey(params.roomId) !== '0' ? disclosures('chatBottom', 'description') : undefined;
}
