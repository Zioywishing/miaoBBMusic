import { bridge } from './App';

// Install only after QuickJS has provided the scoped capability table.
Object.assign(globalThis, { __app: bridge });
export { bridge };
