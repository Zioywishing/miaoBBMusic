// A picker result describes the native request that was matched. Paths, tickets,
// versioned actions, plugin data and provider error strings stay in the host.
type Input =
  | { type: 'pick'; method: string; op: string | null; native: boolean; busy: boolean }
  | { type: 'controller'; native: boolean; save: boolean; busy: boolean }
  | { type: 'save'; busy: boolean }
  | ({ type: 'result'; status: 'ok' | 'cancelled' | 'failed' } & (
      | { phase: 'choosing'; current: boolean; busy: boolean; target: Target }
      | { phase: 'export'; current: boolean; ready: boolean }
      | { phase: 'import' | 'saving' }
    ));

type Target = 'library' | 'lyrics';
type Plan =
  | { action: 'input'; prompt?: string | undefined }
  | { action: 'discard' | 'report' | 'resume' | 'process' | 'save' }
  | { action: 'notice'; message: string }
  | { action: 'open'; kind: 'json' | 'lyrics'; target: Target }
  | { action: 'export'; extension: 'json' | 'm3u8' | 'lrc'; target: Target }
  | { action: 'controllerOpen' | 'controllerSave' | 'desktopOpen' | 'desktopSave' };

function desktopPrompt(method: string): string | undefined {
  switch (method) {
    case 'library.importJson':
      return '输入要合并的 .json 备份文件完整路径';
    case 'library.exportJson':
      return '保存到新的 .json 文件，输入完整路径';
    case 'library.exportM3u8':
      return '导出为 .m3u8 播放列表，输入完整路径';
    default:
      return undefined;
  }
}

function selection(method: string, op: string | null): Plan {
  switch (method) {
    case 'library.importJson':
      return { action: 'open', kind: 'json', target: 'library' };
    case 'library.exportJson':
      return { action: 'export', extension: 'json', target: 'library' };
    case 'library.exportM3u8':
      return { action: 'export', extension: 'm3u8', target: 'library' };
    case 'tracks.lyrics':
      if (op === 'file') return { action: 'open', kind: 'lyrics', target: 'lyrics' };
      if (op === 'export') return { action: 'export', extension: 'lrc', target: 'lyrics' };
  }
  return { action: 'input' };
}

const busy: Plan = { action: 'notice', message: '请先完成当前文件操作' };

export function documentsEvent(event: Input): Plan {
  switch (event.type) {
    case 'pick': {
      // Desktop uses the existing path editor and exclusive file writers.
      if (!event.native) {
        const prompt = desktopPrompt(event.method);
        return prompt !== undefined ? { action: 'input', prompt } : { action: 'input' };
      }
      const plan = selection(event.method, event.op);
      return plan.action !== 'input' && event.busy
        ? { action: 'notice', message: '请先完成当前操作' }
        : plan;
    }
    case 'controller':
      if (!event.native) return { action: event.save ? 'desktopSave' : 'desktopOpen' };
      if (event.busy) return busy;
      return { action: event.save ? 'controllerSave' : 'controllerOpen' };
    case 'save':
      return event.busy ? busy : { action: 'save' };
    case 'result':
      if (event.status === 'cancelled') return { action: 'discard' };
      if ((event.phase === 'choosing' || event.phase === 'export') && !event.current)
        return { action: 'discard' };
      if (event.status === 'failed') return { action: 'report' };
      switch (event.phase) {
        case 'choosing':
          return event.target === 'library' && event.busy
            ? { action: 'notice', message: '已有操作正在进行，请重试' }
            : { action: 'process' };
        case 'import':
          // Continue delivery of the accepted write, including its merge counts.
          return { action: 'resume' };
        case 'export':
          return event.ready
            ? { action: 'save' }
            : { action: 'notice', message: '导出文件不可用，请重试' };
        case 'saving':
          return { action: 'notice', message: '文件已保存' };
      }
  }
}

type Phase = 'choosing' | 'export' | 'import' | 'saving' | 'controller';
type Binding = { id: string; page: number; phase: Phase };
type Delivery =
  | ({ type: 'bind' } & Binding)
  | { type: 'cancel' }
  | { type: 'settle'; id: string; page: number; phase: Phase };
export function createDocuments() {
  let active: Binding | undefined;
  return (e: Input | Delivery) => {
    switch (e.type) {
      case 'bind':
        if (active) return false;
        active = { id: e.id, page: e.page, phase: e.phase };
        return true;
      case 'cancel':
        active = undefined;
        return null;
      case 'settle': {
        if (!active || active.id !== e.id || active.phase !== e.phase) return false;
        const current = active.page === e.page;
        active = undefined;
        return current || e.phase === 'controller' || e.phase === 'saving' || e.phase === 'import';
      }
      case 'result':
        return documentsEvent(e);
      default:
        return documentsEvent({ ...e, busy: !!active || e.busy });
    }
  };
}
