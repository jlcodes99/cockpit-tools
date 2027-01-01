import { create } from 'zustand';
import type { AnnouncementState } from '../types/announcement';
import {
  forceRefreshAnnouncements,
  getAnnouncementState,
  markAllAnnouncementsAsRead,
  markAnnouncementAsRead,
} from '../services/announcementService';

interface AnnouncementStoreState {
  state: AnnouncementState;
  loading: boolean;
  initialized: boolean;
  error: string | null;
  markingAll: boolean;
  fetchState: (forceRefresh?: boolean) => Promise<AnnouncementState>;
  markAsRead: (id: string) => Promise<void>;
  markAllAsRead: () => Promise<void>;
}

function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function acknowledge(state: AnnouncementState, ids: ReadonlySet<string>): AnnouncementState {
  const unreadIds = state.unreadIds.filter(id => !ids.has(id));
  if (state.unreadIds.length === unreadIds.length) return state;
  const unread = new Set(unreadIds);
  const popupAnnouncement = state.announcements.find(item => item.popup && unread.has(item.id)) ?? null;
  return { ...state, unreadIds, popupAnnouncement };
}

export const useAnnouncementStore = create<AnnouncementStoreState>((set, get) => {
  let read = 0;
  const writes = new Map<string | null, Promise<void>>();

  const markRead = (id: string | null) => {
    const pending = writes.get(id);
    if (pending) return pending;
    const ids = new Set(id === null ? get().state.unreadIds : [id]);
    const task = (id === null ? markAllAnnouncementsAsRead([...ids]) : markAnnouncementAsRead(id))
      .then(() => {
        // Apply only acknowledged ids. A list refresh can discover additional
        // announcements while a mark-all operation is still in progress.
        set({ state: acknowledge(get().state, ids) });
      })
      .catch(error => set({ error: errorText(error) }))
      .finally(() => {
        writes.delete(id);
        if (id === null) set({ markingAll: false });
      });
    writes.set(id, task);
    set({ error: null, markingAll: writes.has(null) });
    return task;
  };

  return {
    state: { announcements: [], unreadIds: [], popupAnnouncement: null },
    loading: false,
    initialized: false,
    markingAll: false,
    error: null,

    fetchState: async (forceRefresh = false) => {
      const request = ++read;
      const before = get().state;
      set({ loading: true, error: null });
      try {
        let next = await (forceRefresh ? forceRefreshAnnouncements() : getAnnouncementState());
        if (request !== read) return get().state;
        // Do not turn a just-acknowledged item back into an unread popup if
        // this snapshot was taken before its write completed.
        if (get().state !== before) {
          const currentUnread = new Set(get().state.unreadIds);
          const acknowledged = new Set(before.unreadIds.filter(id => !currentUnread.has(id)));
          next = acknowledge(next, acknowledged);
        }
        set({ state: next, loading: false, initialized: true });
        return next;
      } catch (error) {
        if (request === read) set({ loading: false, initialized: true, error: errorText(error) });
        return get().state;
      }
    },
    markAsRead: id => markRead(id),
    markAllAsRead: () => markRead(null),
  };
});
