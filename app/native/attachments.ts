import type { NodeHandle } from '@lim/ui-core';
type Layer = 'outgoing' | 'chrome' | 'overlay' | 'underlay';

// Only a mounted node may be exported to the owner. The host releases its
// children before unmounting the Signals tree. A later mount starts empty.
export function nativeLayers() {
  const handles = new Map<Layer, NodeHandle>();
  function attach(layer: Layer) {
    return (handle: NodeHandle) => {
      if (handles.has(layer)) throw new Error('Duplicate native layer ' + layer);
      handles.set(layer, handle);
      return () => {
        handles.delete(layer);
      };
    };
  }
  function get(layer: Layer) {
    const handle = handles.get(layer);
    if (handle == null) throw new Error('Detached native layer ' + layer);
    return handle;
  }
  return { attach, get };
}
