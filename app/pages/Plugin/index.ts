import { scroll, type PageInput } from '../../contracts/sections';

export function Plugin({ params }: PageInput) {
  if (!params?.extension) return scroll();

  return scroll(
    { kind: 'gap', height: 8 },
    { kind: 'extensionPanel', width: 640 },
    { kind: 'gap', height: 28 },
  );
}
