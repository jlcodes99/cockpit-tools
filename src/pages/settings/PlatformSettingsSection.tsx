import type { ReactNode } from 'react';

import { usePlatformLayoutStore } from '../../stores/usePlatformLayoutStore';
import { isPlatformAvailable, type PlatformId } from '../../types/platform';

/**
 * 平台设置分区容器。
 *
 * 平台在「平台布局」中被禁用时整个分区不再渲染，避免用户去配置一个
 * 后台已经完全停摆的平台。顺序仍由调用方传入的 order 控制，与平台布局
 * 中的自定义排序保持一致。`active` 为 false 时默认不渲染，供平台设置页
 * 的芯片切换一次只挂载当前平台分区；传入 `keepMounted` 后改为保留挂载仅
 * 隐藏，切走的平台未保存的本地草稿不会丢失。
 */
export function PlatformSettingsSection({
  platformId,
  order,
  active = true,
  keepMounted = false,
  children,
}: {
  platformId: PlatformId;
  order: number;
  active?: boolean;
  keepMounted?: boolean;
  children: ReactNode;
}) {
  const disabled = usePlatformLayoutStore((state) =>
    state.disabledPlatformIds.includes(platformId),
  );

  if (disabled || !isPlatformAvailable(platformId)) {
    return null;
  }

  if (!active && !keepMounted) {
    return null;
  }

  return (
    <div className="anim-layered anim-fast" style={{ order }} hidden={!active}>
      {children}
    </div>
  );
}
