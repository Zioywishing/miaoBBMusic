export type CalendarDay = { date: string; isToday: boolean; dayOfWeek: number; count: number };
export type SeasonFacts = {
  followType: string;
  followStatus: string;
  timelineType: string;
  date: string;
  total: string;
  days: CalendarDay[];
};
type SeasonChoice = {
  label: string;
  active: boolean;
  target:
    | { tab: 'pgc'; followType: number; followStatus?: number }
    | { tab: 'timeline'; timelineType?: number; date?: string };
};
type Mark = { label: string; command: 'mark'; status: number; text: string };
type Unfollow = { label: string; command: 'unfollow'; prompt: string };
export type SubscriptionSection =
  | { kind: 'subscriptionTabs'; kinds: SeasonChoice[]; states: SeasonChoice[]; count?: string }
  | {
      kind: 'subscriptionNotice';
      title: string;
      hint: string;
      label: string;
      target: 'search' | 'login' | { tab: 'pgc'; followType: number; followStatus: number };
    }
  | {
      kind: 'seasonGrid';
      loading: boolean;
      menu: (Mark | Unfollow)[];
      withStatus: boolean;
      unwatched: string;
      footer: string;
    }
  | {
      kind: 'calendarTabs';
      types: SeasonChoice[];
      days: SeasonChoice[];
      loading: boolean;
      count?: string;
    }
  | { kind: 'episodeGrid'; loading: boolean; empty: string; time: string; untitled: string };
