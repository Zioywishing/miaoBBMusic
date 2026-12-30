import { folderControls, remoteFolder, resourceActions, type FolderEvent } from './folderControls';
import { messageBindings, type MessageFacts } from '../inbox/links';
import { pagination } from '../../composables/pagination';
import { completion, type Completion } from './completion';
import type { Fields } from '../../utils/scalars';
import { request, local, daySelection, scheduleEntry, folderOrder, resources } from './policy';
import { activity, download, listSummary } from './activity';
import {
  summary,
  validate,
  selection,
  confirmed,
  type FavoriteDrafts,
  importPlan,
} from '../favorites/selection';

type Event =
  | Completion
  | { op: 'messages'; items: MessageFacts[] }
  | { op: 'access'; name: string; p: Fields; status: string }
  | { op: 'request'; name: string; p: Fields; status: unknown }
  | {
      op: 'local';
      name: string;
      from: Fields;
      to: Fields;
      items: boolean;
      days: boolean;
      tree: boolean;
    }
  | { op: 'next'; p: Fields; more: boolean; changed: boolean; kind: string }
  | { op: 'days'; days: Fields[]; date: unknown }
  | { op: 'episodes'; items: Fields[] }
  | { op: 'activity'; kind: string; p: Fields; items: Fields[] }
  | { op: 'downloads'; p: Fields; status: string[] }
  | { op: 'summary'; kind: string; p: Fields; count: number; done: number; running: boolean }
  | FolderEvent
  | { op: 'folders'; p: Fields; items: Fields[] }
  | { op: 'folderOrder'; query: string; sort: string }
  | { op: 'folder'; requested: number | null; first: number | null; root: number | null }
  | { op: 'resources'; p: Fields; signed: boolean; subscribed: boolean; count: number }
  | { op: 'resourceItems'; writable: boolean; items: Fields[] }
  | { op: 'receipt'; receipts: Parameters<typeof summary>[0] }
  | { op: 'validate'; data: Fields }
  | { op: 'selection'; scope: string; targets: Parameters<typeof selection>[1]; actual: Fields[] }
  | { op: 'confirmed'; writes: Parameters<typeof confirmed>[0]; added: string[]; removed: string[] }
  | { op: 'editFavorite'; video: string; edit: Fields }
  | {
      op: 'draft';
      p: Fields;
      rows: (Fields | null)[];
      final?: boolean;
      pending: boolean;
      loading: boolean;
    }
  | { op: 'import'; page: number; more: boolean; items: Fields[]; target: string; name: string };

export function createLibrary(favorites: FavoriteDrafts) {
  return function libraryEvent(e: Event) {
    switch (e.op) {
      case 'messages':
        return messageBindings(e.items);
      case 'completion':
        return completion(e);
      case 'access':
        return request(e.name, e.p, e.status).access;
      case 'request':
        return request(e.name, e.p, e.status);
      case 'local':
        return local(e.name, e.from, e.to, e.items, e.days, e.tree);
      case 'next':
        return pagination(e);
      case 'days':
        return daySelection(e.days, e.date);
      case 'episodes':
        return e.items.map(scheduleEntry);
      case 'activity':
        return activity(e.kind, e.p, e.items);
      case 'downloads':
        return e.status.map((s) => download(e.p.tab, s));
      case 'summary':
        return listSummary(e.kind, e.p, e.count, e.done, e.running);
      case 'folderControls':
      case 'localFolders':
        return folderControls(e);
      case 'folders':
        return e.items.map((f) => remoteFolder(e.p, f));
      case 'folderOrder':
        return folderOrder(e.query, e.sort);
      case 'folder':
        return e.requested ?? e.first ?? e.root;
      case 'resources': {
        const facts = resources(e.p, e.signed, e.subscribed, e.count);
        return { ...facts, menu: resourceActions(facts) };
      }
      case 'resourceItems':
        return e.items.map((i) => ({
          open: i.invalid !== true,
          organize: e.writable && !!i.aid && i.invalid !== true,
          remove: e.writable && !!i.aid,
        }));
      case 'receipt':
        return summary(e.receipts);
      case 'validate':
        return validate(e.data);
      case 'selection':
        return selection(e.scope, e.targets, e.actual);
      case 'confirmed':
        return confirmed(e.writes, e.added, e.removed);
      case 'editFavorite':
        return favorites.edit(e.video, e.edit);
      case 'draft':
        return favorites.view(String(e.p.pick ?? ''), e.rows, e.pending, e.loading, e.final);
      case 'import':
        return importPlan(e.page, e.more, e.items, e.target, e.name);
    }
  };
}
