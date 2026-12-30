export type ChatFacts = { signed: boolean; pending: boolean; connection: string };
export type RoomView = { expanded: boolean; bottom: boolean };
export type ChatPanel = RoomView & {
  title: string;
  status: string;
  indicator: 'connected' | 'pulse' | 'quiet';
  empty: string;
  jump: string;
  editor:
    | { kind: 'send'; dim: boolean; placeholder: string; label: string; prompt: string | null }
    | { kind: 'login'; placeholder: string; label: string; dest: 'login' };
};
