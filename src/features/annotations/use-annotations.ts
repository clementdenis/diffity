// Fork: loads an agent's markers and view state for the review session on screen, and keeps them fresh.
import { useEffect, useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import type { DiffFile } from '@/lib/diff-parser';
import * as tauri from '../../lib/tauri';
import { queryClient } from '../../lib/query-client';
import type { FileClass } from '../classify/classes';
import { applyScope, type Marker, type ViewState } from './annotations';

const markersKey = (sessionId: string | null) => ['fork', 'markers', sessionId];
const viewStateKey = (sessionId: string | null) => ['fork', 'view-state', sessionId];

export function useMarkers(sessionId: string | null) {
  return useQuery({
    queryKey: markersKey(sessionId),
    queryFn: () => invoke<Marker[]>('get_annotations', { sessionId }),
    enabled: !!sessionId,
  });
}

export function useAgentViewState(sessionId: string | null) {
  return useQuery({
    queryKey: viewStateKey(sessionId),
    queryFn: () => invoke<ViewState>('get_view_state', { sessionId }),
    enabled: !!sessionId,
  });
}

/** Agents' view tools end with the app's `threads-changed` event for their session; reload then. */
export function useViewRefresh(sessionId: string | null) {
  useEffect(() => {
    if (!sessionId) {
      return;
    }
    const unlisten = tauri.onThreadsChanged((payload) => {
      if (payload.sessionId === sessionId) {
        void queryClient.invalidateQueries({ queryKey: markersKey(sessionId) });
        void queryClient.invalidateQueries({ queryKey: viewStateKey(sessionId) });
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [sessionId]);
}

/** The page's files narrowed to the agent's scope, if it set one. */
export function useScopedFiles(files: DiffFile[] | undefined, sessionId: string | null, classes: Map<string, FileClass>): DiffFile[] | undefined {
  const { data } = useAgentViewState(sessionId);
  const scope = data?.scope ?? null;
  return useMemo(() => (files && scope ? applyScope(files, scope, classes) : files), [files, scope, classes]);
}

export async function clearScope(sessionId: string) {
  await invoke('clear_view_scope', { sessionId });
  await queryClient.invalidateQueries({ queryKey: viewStateKey(sessionId) });
}

export async function clearMarkers(sessionId: string) {
  await invoke('clear_annotations', { sessionId, set: null });
  await queryClient.invalidateQueries({ queryKey: markersKey(sessionId) });
}
