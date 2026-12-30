export interface PhotoControls {
  size: number;
  arrows: boolean;
  loading: string;
  missing: string;
  retry: string;
  links: readonly { target: 'original' | 'post'; label: string }[];
  steps: readonly { direction: 'previous' | 'next'; label: string; icon: string }[];
}
