import { HitMode, taffy, type Color4f, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  computed,
  createPicture,
  readProp,
  type LimChild,
  type PictureCommandInput,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import { buildIconCommands, type IconName } from './icons/lucide';

export interface IconProps {
  readonly name: Prop<IconName>;
  readonly size: Prop<number>;
  readonly color: Prop<Color4f>;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
}

export function Icon(scope: Scope, props: IconProps): LimChild {
  const picture = createPicture(
    scope,
    () => {
      const name = readProp(props.name);
      const size = readProp(props.size);
      const color = readProp(props.color);
      return [name, size, color[0], color[1], color[2], color[3]] as const;
    },
    ([name, size, r, g, b, a]): PictureCommandInput | null => {
      if (!Number.isFinite(size) || size <= 0 || a <= 0) {
        return null;
      }
      const commands = buildIconCommands(name, size, [r, g, b, a]);
      if (commands.length === 0) {
        return null;
      }
      return {
        commands,
        cullRect: [0, 0, size, size],
      };
    },
  );

  const nodeStyle = computed<TaffyStyle>(() => {
    const t = taffy();
    const rawSize = readProp(props.size);
    const size = Number.isFinite(rawSize) && rawSize > 0 ? rawSize : 0;
    const dim = t.Dimension.length(size);
    const extra = readProp(props.style);
    if (extra === undefined) {
      return {
        flexShrink: 0,
        size: { width: dim, height: dim },
      };
    }
    return {
      ...extra,
      flexShrink: extra.flexShrink ?? 0,
      size: {
        width: extra.size?.width ?? dim,
        height: extra.size?.height ?? dim,
      },
    };
  });

  const visual = computed<VisualSpec>(() => {
    const handle = picture();
    const rawSize = readProp(props.size);
    const size = Number.isFinite(rawSize) && rawSize > 0 ? rawSize : 0;
    if (handle === null || size <= 0) {
      return { hit: HitMode.IgnoreSubtree };
    }
    return {
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'picture',
          handle,
          bounds: { kind: 'Envelope', rect: [0, 0, size, size] },
        },
      ],
    };
  });

  return LimNode({
    style: nodeStyle,
    visual,
  });
}
