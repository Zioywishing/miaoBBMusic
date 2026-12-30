// Only discrete facts enter the controller. Connection ids, text, geometry,
// decoder clocks and artwork stay with the owner of the native resources.
type Focus = {
  op: 'focus';
  focused: boolean;
  composer: boolean;
  grid: boolean;
  sending: boolean;
  wantsText: boolean;
};

export type Presentation = {
  op: 'presentation';
  route: string;
  narrow: boolean;
  dark: boolean;
  hero: boolean;
  room: boolean;
  pending: boolean;
  fullscreen: boolean;
  stage: boolean;
  attached: boolean;
  portrait: boolean;
  autoRotate: boolean | null;
  locked: boolean;
  modal: boolean;
  editing: boolean;
  audioOnly: boolean;
  paused: boolean;
  ended: boolean;
  failed: boolean;
  loading: boolean;
  transition: boolean;
  published: boolean;
  force: boolean;
};

function editorFocus(e: Focus) {
  if (e.composer) {
    if (e.focused && e.grid) return 'hideGrid';
    if (!e.focused && !e.grid && !e.sending) return 'saveDraft';
    return 'keep';
  }
  if (e.focused) return 'focus';
  return e.wantsText ? 'blur' : 'keep';
}

function presentation(e: Presentation) {
  const video = e.stage && e.attached && !e.audioOnly;
  const playing = !e.paused && !e.ended && !e.failed;
  const inlineVideo =
    e.narrow &&
    !e.fullscreen &&
    (((e.route === 'detail' || e.route === 'player') && (e.pending || e.attached || e.hero)) ||
      (e.route === 'live' && e.room));
  const light = !e.dark && e.route !== 'image';
  return {
    allowRotation:
      video && e.autoRotate !== false && !e.locked && !e.portrait && !e.modal && !e.editing,
    keepScreenOn: video && playing,
    lightStatusBar: light && !inlineVideo,
    lightNavBar: light,
    keepSearch: e.route === 'search' && !e.modal,
    playing,
    session: !e.attached ? 'stop' : e.transition && !e.published && !e.force ? 'wait' : 'publish',
    backgroundMs: e.loading ? 250 : e.paused && !e.ended ? 1000 : 500,
  };
}

export function platformEvent(event: Focus | Presentation) {
  switch (event.op) {
    case 'focus':
      return editorFocus(event);
    case 'presentation':
      return presentation(event);
  }
}
