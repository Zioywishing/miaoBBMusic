import { batch, computed, signal } from '@lim/signals-runtime';
import type { TrayIntent } from '../../contracts/controls';
import { pickDownload, type DownloadDraft } from '../../stores/downloads';
export function createTray() {
  const list = signal<string | undefined>(undefined);
  const season = signal<number | null | undefined>(undefined);
  const query = signal<string | null | undefined>(undefined);
  const subtitles = signal<string | undefined>(undefined);
  const reorder = signal<boolean | undefined>(undefined);
  const scenes = signal<boolean | undefined>(undefined);
  const order = signal<boolean | undefined>(undefined);
  const aspect = signal<string | undefined>(undefined);
  const mirror = signal<boolean | undefined>(undefined);
  const quality = signal<number | undefined>(undefined);
  const audio = signal<boolean | undefined>(undefined);
  const mode = signal<number | undefined>(undefined);
  const color = signal<string | undefined>(undefined);
  const selection = signal<DownloadDraft | undefined>(undefined);
  function apply(e: TrayIntent) {
    batch(() => {
      switch (e.kind) {
        case 'chooseList':
          list(e.tab);
          query('');
          break;
        case 'chooseSeason':
          season(e.index);
          query('');
          break;
        case 'findEpisode':
          query(e.text);
          break;
        case 'findSubtitle':
          subtitles(e.text);
          break;
        case 'openQueue':
          season(null);
          query(null);
          selection(undefined);
          break;
        case 'drawerReorder':
          reorder(e.enabled);
          break;
        case 'scenes':
          scenes(e.enabled);
          break;
        case 'pluginOrder':
          order(e.enabled);
          break;
        case 'mirror':
          mirror(e.enabled);
          break;
        case 'aspect':
          aspect(e.ratio);
          break;
        case 'downloadQuality':
          quality(e.value);
          break;
        case 'downloadAudio':
          audio(e.enabled);
          break;
        case 'danmakuMode':
          mode(e.value);
          break;
        case 'danmakuColor':
          color(e.value);
          break;
        case 'pickDownload':
          if (e.mode === (audio() ? 'audio' : 'video')) selection(pickDownload(selection(), e));
          break;
      }
    });
  }
  const view = computed(() => ({
    drawerQueueTab: list(),
    drawerSeason: season(),
    drawerQuery: query(),
    drawerSubtitleQuery: subtitles(),
    drawerReorder: reorder(),
    drawerManageScenes: scenes(),
    drawerPluginOrder: order(),
    aspectRatio: aspect(),
    mirrorHorizontal: mirror(),
    drawerQuality: quality(),
    drawerAudio: audio(),
    drawerDmMode: mode(),
    drawerDmColor: color(),
    drawerDownloads: selection()?.items,
    drawerDownloadFor: selection()?.source,
    drawerLimit: selection()?.limit,
  }));
  return { apply, view };
}
