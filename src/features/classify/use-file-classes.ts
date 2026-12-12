// Fork: loads file classes for the open diff and applies the user's class preferences to its files.
import { useEffect, useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { create } from 'zustand';
import type { DiffFile } from '@/lib/diff-parser';
import { getRepoPath } from '../../lib/api';
import { getFilePath } from '../../lib/diff-utils';
import type { TreeNode } from '../../lib/file-tree';
import { arrangeFiles, classMap, collapsedByClass, groupedTree, type FileClass, type FileClassName } from './classes';

const PREFS_KEY = 'diffity-fork-classes';

interface StoredPrefs {
  order: 'path' | 'review';
  hidden: FileClassName[];
  collapseSkim: boolean;
}

interface ClassState extends StoredPrefs {
  /** Classes of the diff on screen, by path; empty while they load. */
  classes: Map<string, FileClass>;
}

function readPrefs(): StoredPrefs {
  const fallback: StoredPrefs = { order: 'review', hidden: [], collapseSkim: true };
  try {
    return { ...fallback, ...(JSON.parse(localStorage.getItem(PREFS_KEY) ?? '{}') as Partial<StoredPrefs>) };
  } catch {
    return fallback;
  }
}

export const useClassStore = create<ClassState>(() => ({ ...readPrefs(), classes: new Map() }));

export function setClassPrefs(change: Partial<StoredPrefs>) {
  useClassStore.setState(change);
  const { order, hidden, collapseSkim } = useClassStore.getState();
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify({ order, hidden, collapseSkim }));
  } catch {
    return;
  }
}

export function toggleHiddenClass(name: FileClassName) {
  const { hidden } = useClassStore.getState();
  setClassPrefs({ hidden: hidden.includes(name) ? hidden.filter((h) => h !== name) : [...hidden, name] });
}

export function fileClassesOptions(repoPath: string, ref: string, fingerprint: string | undefined) {
  return {
    queryKey: ['fork', 'file-classes', repoPath, ref, fingerprint ?? null],
    queryFn: () => invoke<FileClass[]>('get_file_classes', { repoPath, ref, fingerprint: fingerprint ?? null }),
    enabled: !!fingerprint,
    staleTime: Infinity,
  };
}

/** The open diff's classes by path (empty while they load), also published to the sidebar's badges and menu. */
export function useFileClasses(ref: string, fingerprint: string | undefined): Map<string, FileClass> {
  const { data } = useQuery(fileClassesOptions(getRepoPath(), ref, fingerprint));
  const classes = useMemo(() => classMap(data), [data]);
  useEffect(() => {
    useClassStore.setState({ classes });
  }, [classes]);
  useEffect(() => () => useClassStore.setState({ classes: new Map() }), []);
  return classes;
}

/** The diff page's files: hidden classes left out, in the chosen order. */
export function useArrangedFiles(files: DiffFile[] | undefined, classes: Map<string, FileClass>, flat: boolean): DiffFile[] | undefined {
  const order = useClassStore((s) => s.order);
  const hidden = useClassStore((s) => s.hidden);
  // A new array when "Collapse skim" flips, so the page rebuilds its collapsed files (it does so when its files change).
  const collapseSkim = useClassStore((s) => s.collapseSkim);
  return useMemo(
    () => (files ? arrangeFiles(files, classes, { order, hidden: new Set(hidden) }, flat) : files),
    [files, classes, order, hidden, flat, collapseSkim],
  );
}

/** The paths that start collapsed: viewed files, plus skim and mechanical ones when "Collapse skim" is on. */
export function useCollapsedByDefault(reviewed: Set<string>, classes: Map<string, FileClass>): Set<string> {
  const collapseSkim = useClassStore((s) => s.collapseSkim);
  return useMemo(() => {
    if (!collapseSkim || classes.size === 0) {
      return reviewed;
    }
    const paths = new Set(reviewed);
    for (const fc of classes.values()) {
      if (collapsedByClass(fc)) {
        paths.add(fc.path);
      }
    }
    return paths;
  }, [reviewed, classes, collapseSkim]);
}

/** The sidebar tree grouped by review group, or `null` for upstream's plain tree (path order, or classes missing). */
export function useGroupedTree(files: DiffFile[]): TreeNode[] | null {
  const classes = useClassStore((s) => s.classes);
  const order = useClassStore((s) => s.order);
  return useMemo(() => {
    if (order !== 'review' || classes.size === 0 || !files.every((file) => classes.has(getFilePath(file)))) {
      return null;
    }
    return groupedTree(files, classes);
  }, [files, classes, order]);
}

export function useFileClass(path: string): FileClass | undefined {
  return useClassStore((s) => s.classes.get(path));
}
