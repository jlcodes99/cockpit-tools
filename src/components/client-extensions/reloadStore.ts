import { create } from 'zustand';
import { reloadClients } from '../../services/clientExtensionsService';
import { createReloadQueue, type ReloadNotices } from './reload';
import type { Kind } from './matrix';

export const useReloadNotices = create<Record<Kind, ReloadNotices>>(() => ({
  mcp: new Map(),
  skills: new Map(),
}));

export const reloadQueues = {
  mcp: createReloadQueue('mcp', reloadClients, (mcp) => useReloadNotices.setState({ mcp })),
  skills: createReloadQueue('skills', reloadClients, (skills) => useReloadNotices.setState({ skills })),
};
