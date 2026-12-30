import { scroll } from '../../contracts/sections';
export function Plugins() {
  return scroll(
    { kind: 'gap', height: 8 },
    { kind: 'extensions', width: 640 },
    { kind: 'gap', height: 28 },
  );
}
