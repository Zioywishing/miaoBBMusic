// Native keeps the signed package, controller data, model bytes and task handles.
// None of the counters below are frame counters. The UI only needs presence bits.
export type PackageFacts =
  | { present: false; loading: boolean }
  | {
      present: true;
      enabled: boolean;
      mbx: boolean;
      error: boolean;
      signed: boolean;
      bundled: boolean;
      remove: boolean;
      rollback: boolean;
      model: boolean;
      progress: boolean;
      importing: boolean;
      connected: boolean;
      ready: boolean;
      running: boolean;
      phase: boolean;
      modelState: boolean;
      video: boolean;
      service: boolean;
      effect: boolean;
      script: boolean;
      task: boolean;
      frames: boolean;
      interpolate: boolean;
      playing: boolean;
      panel: boolean;
      window: boolean;
      pcm: boolean;
      order: number;
      count: number;
      controller: null | {
        error: boolean;
        commands: boolean;
        job: null | {
          running: boolean;
          cancelled: boolean;
          message: boolean;
          failed: boolean;
          artifact: boolean;
        };
      };
    };
export type PackagePart =
  | { kind: 'loading' | 'heading' | 'error' | 'frameInfo' | 'commands' | 'space' }
  | {
      kind: 'missing' | 'disabled' | 'retry' | 'cancel' | 'progress' | 'lockedModel';
      label: string;
    }
  | { kind: 'signature'; label: string; stamp: boolean }
  | { kind: 'versions'; remove: boolean; rollback: string | null }
  | {
      kind: 'models';
      heading: string;
      downloaded: string;
      download: string;
      active: string;
      choose: string;
      remove: string;
      import: string;
    }
  | { kind: 'status'; source: 'status' | 'window' | 'model' | 'video' | 'text'; label: string }
  | { kind: 'job'; fallback: string; progress: boolean; cancel: boolean; button: string | null }
  | { kind: 'controls' | 'routing'; ready: boolean }
  | { kind: 'panel'; ready: boolean; reload: string }
  | { kind: 'order'; label: string; up: string | null; down: string | null };
