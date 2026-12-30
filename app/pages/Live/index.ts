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
export function Live(p: PageInput, s: Snapshot): Plan {
  const data = s.community;
  if (numberKey(p.params?.roomId) !== '0' || data?.hasRoom) {
    const { box, wide, side } = splitPlayer(p, true);
    const online = data?.online === true;
    return {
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
    if (!followed) rows.push({ kind: 'liveAreas' });
    rows.push({ kind: 'liveRooms' });
  }
  return scroll(...rows);
}
export function model({ params }: import('../../router/routes').Route) {
  return numberKey(params.roomId) !== '0' ? disclosures('chatBottom', 'description') : undefined;
}
