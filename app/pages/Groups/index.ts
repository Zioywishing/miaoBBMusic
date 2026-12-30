import { For } from '@lim/signals-runtime';
import {
  scroll,
  template,
  type WidgetTree,
  type PageInput,
  type Snapshot,
  type GroupWidget,
} from '../../contracts/sections';
import { membership, model } from './membership';
export { model };

const create = { label: '新建分组', prompt: '分组名称（1 至 16 个字）' };
function Members(tree: WidgetTree) {
  return tree.group(
    For({
      each: tree.items,
      key: (item) => item.key,
      children: (_, item) => {
        const card = tree.widget(item().key);
        const current = item().row;
        if (current.kind !== 'groupList' || current.widget.part !== 'switches') return card;
        // Animated thumbs are painted into the card. Each text/hit pair has
        // its own attachment, independent of the current checked set.
        return tree.group(
          card,
          For({
            each: () => {
              const row = item().row;
              return row.kind === 'groupList' && row.widget.part === 'switches'
                ? row.widget.rows.map(({ id }, index) => `group.${index}.${id}`)
                : [];
            },
            key: (key) => key,
            children: (_, key) => tree.outlet(key()),
          }),
        );
      },
    }),
  );
}
export function groupSections(input: PageInput, snapshot: Snapshot): GroupWidget[] {
  const data = snapshot.community;
  const tags = data?.membership;
  const editor = input.editor ?? membership(tags ?? null, null).visible;
  if (data?.mid) {
    const parts: GroupWidget[] = [
      {
        part: 'assignmentHeading',
        label: '设置分组',
        named: '设置分组 · $name',
        hint: '选择要加入的分组，默认分组与其他分组互斥',
      },
    ];
    if (!tags?.tags.length)
      parts.push(
        snapshot.pending
          ? { part: 'assignmentPlaceholder' }
          : { part: 'empty', message: '暂无可用分组' },
      );
    else if (data.matchingGroup) {
      parts.push({ part: 'switches', rows: editor.rows, unit: ' 人' });
      parts.push({
        part: 'submit',
        create,
        save: editor.save,
        commit: '保存',
        reset: '取消',
        done: '完成',
      });
    }
    return parts;
  }
  if (data?.tag) {
    const parts: GroupWidget[] = [{ part: 'membersHeading', fallback: '分组成员', unit: ' 人' }];
    if (!data.members)
      parts.push(
        snapshot.pending
          ? { part: 'peoplePlaceholder' }
          : { part: 'empty', message: '这个分组还没有成员' },
      );
    else {
      parts.push({ part: 'people', assign: '设置分组' });
      if (snapshot.next) parts.push({ part: 'append', label: '加载更多' });
    }
    return parts;
  }
  const parts: GroupWidget[] = [{ part: 'create', ...create }];
  parts.push(
    !tags?.tags.length
      ? snapshot.pending
        ? { part: 'tagsPlaceholder' }
        : { part: 'empty', message: '暂无关注分组' }
      : {
          part: 'tags',
          rows: editor.rows,
          unit: ' 人',
          rename: '重命名',
          prompt: '重命名分组',
          remove: '删除',
          confirm: '删除分组「$name」？组内的 UP 主仍会保留关注。',
        },
  );
  return parts;
}
export function Groups(p: PageInput, s: Snapshot) {
  const groups = groupSections(p, s).map((widget) => ({
    kind: 'groupList' as const,
    widget,
    width: 760,
  }));
  return { ...scroll({ kind: 'errors' }, ...groups), [template]: Members };
}
