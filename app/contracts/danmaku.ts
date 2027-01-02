export type DanmakuStyle = {
  opacity: number;
  speed: number;
  area: number;
  fontSize: number;
  top: boolean;
  bottom: boolean;
  scroll: boolean;
  preventOverlap: boolean;
};

export interface CommentRecord {
  id: number;
  time: number;
  text: string;
  mode: 'scroll' | 'reverse' | 'top' | 'bottom';
  rgb: number;
  own?: boolean;
}
export interface LiveWindow {
  room: string;
  style: DanmakuStyle;
  comments: readonly { id: number; text: string; color: string; isSelf: boolean }[];
}
