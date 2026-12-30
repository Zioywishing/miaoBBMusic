import { computed, signal } from '@lim/signals-runtime';
import { bindControls } from '../../composables/useControls';
import type { RoomIntent } from '../../contracts/controls';
import type { ChatFacts, ChatPanel, RoomView } from '../../contracts/chat';

export function roomControls() {
  const description = signal(false);
  const bottom = signal(false);
  const project = computed(() => ({ room: { expanded: description(), bottom: bottom() } }));
  return {
    ...bindControls<RoomIntent>(
      ['description', 'chatBottom'],
      (e) => {
        if (e.kind === 'description') description(e.open);
        else bottom(e.open);
      },
      () => ({}),
    ),
    binding: { project },
  };
}

export function chatPanel(
  room: RoomView | undefined,
  online: boolean,
  facts: ChatFacts | undefined,
): ChatPanel {
  const connected = online && facts?.connection === 'connected';
  const waiting = online && facts?.connection === 'connecting';
  return {
    title: '实时聊天',
    expanded: room?.expanded ?? false,
    bottom: room?.bottom ?? false,
    status: !online ? '未开播' : connected ? '已连接' : waiting ? '连接中…' : '离线',
    indicator: connected ? 'connected' : waiting ? 'pulse' : 'quiet',
    empty: online ? '等待新的弹幕消息…' : '开播后实时弹幕将在此显示',
    jump: '回到底部',
    editor: facts?.signed
      ? {
          kind: 'send',
          dim: !online,
          placeholder: online ? '发一条弹幕…' : '主播未开播，开播后可发送弹幕',
          label: '发送',
          prompt: online && !facts.pending ? '发送直播弹幕' : null,
        }
      : { kind: 'login', placeholder: '登录后参与直播聊天', label: '去登录', dest: 'login' },
  };
}
