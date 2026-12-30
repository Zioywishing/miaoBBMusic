import { command, type Command } from './controller';
import {
  lifecycle,
  type Lifecycle,
  catalog,
  action,
  surface,
  type Catalog,
  type Action,
  type Surface,
} from './management';
import { scene, type Scene } from './scenes';

export function pluginsEvent(event: Command | Lifecycle | Catalog | Action | Surface | Scene) {
  switch (event.type) {
    case 'activation':
    case 'playbackBoundary':
      return lifecycle(event);
    case 'command':
      return command(event);
    case 'catalog':
      return catalog(event);
    case 'action':
      return action(event);
    case 'surface':
      return surface(event);
    case 'effects':
    case 'applied':
    case 'scene':
    case 'sceneResult':
      return scene(event);
    default:
      throw new Error('未知插件事件');
  }
}
