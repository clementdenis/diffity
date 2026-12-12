// Fork: file classes (src-tauri/src/classify) on the front end: review groups, review order and the grouped tree.
import type { DiffFile } from '@/lib/diff-parser';
import { getFilePath } from '../../lib/diff-utils';
import { buildFileTree, collapseSingleChildDirs, orderLikeSidebar, sortTree, type TreeNode } from '../../lib/file-tree';

export type FileClassName =
  | 'source'
  | 'test'
  | 'migration'
  | 'ci'
  | 'build'
  | 'config'
  | 'manifest'
  | 'docs'
  | 'lockfile'
  | 'generated'
  | 'vendored'
  | 'binary';

export type Mechanical = 'whitespace' | 'reformat' | 'rename' | 'mode';

export interface FileClass {
  path: string;
  class: FileClassName;
  mechanical?: Mechanical;
  /** Why, for a tooltip. */
  reason: string;
  /** The deciding rule, e.g. `roles:test.suffix._test.go`, `gitattributes:linguist-generated`, `default`. */
  rule: string;
  /** For a test, the changed file it covers. */
  pairsWith?: string;
}

export type ClassGroup = 'read' | 'build' | 'deps' | 'docs' | 'skim' | 'mechanical';

/** Review order: what to read first. */
export const GROUPS: { id: ClassGroup; label: string }[] = [
  { id: 'read', label: 'Read' },
  { id: 'build', label: 'Build & config' },
  { id: 'deps', label: 'Dependencies' },
  { id: 'docs', label: 'Docs' },
  { id: 'skim', label: 'Skim' },
  { id: 'mechanical', label: 'Mechanical' },
];

export const CLASSES: { id: FileClassName; label: string; group: ClassGroup }[] = [
  { id: 'source', label: 'Source', group: 'read' },
  { id: 'test', label: 'Tests', group: 'read' },
  { id: 'migration', label: 'Migrations', group: 'read' },
  { id: 'ci', label: 'CI', group: 'build' },
  { id: 'build', label: 'Build', group: 'build' },
  { id: 'config', label: 'Config', group: 'build' },
  { id: 'manifest', label: 'Dependency manifests', group: 'deps' },
  { id: 'docs', label: 'Docs', group: 'docs' },
  { id: 'lockfile', label: 'Lockfiles', group: 'skim' },
  { id: 'generated', label: 'Generated', group: 'skim' },
  { id: 'vendored', label: 'Vendored', group: 'skim' },
  { id: 'binary', label: 'Binary', group: 'skim' },
];

const GROUP_OF = new Map(CLASSES.map((c) => [c.id, c.group]));

export const MECHANICAL_LABELS: Record<Mechanical, string> = {
  whitespace: 'whitespace only',
  reformat: 'reformat',
  rename: 'pure rename',
  mode: 'mode change',
};

export function groupOf(fc: FileClass): ClassGroup {
  const group = GROUP_OF.get(fc.class) ?? 'read';
  return fc.mechanical && group !== 'skim' ? 'mechanical' : group;
}

/** Skim and mechanical files start collapsed. */
export function collapsedByClass(fc: FileClass): boolean {
  const group = groupOf(fc);
  return group === 'skim' || group === 'mechanical';
}

export function classMap(classes: FileClass[] | undefined): Map<string, FileClass> {
  return new Map((classes ?? []).map((fc) => [fc.path, fc]));
}

function byGroup(files: DiffFile[], classes: Map<string, FileClass>): Map<ClassGroup, DiffFile[]> {
  const groups = new Map<ClassGroup, DiffFile[]>();
  for (const file of files) {
    const fc = classes.get(getFilePath(file));
    const group = fc ? groupOf(fc) : 'read';
    groups.set(group, [...(groups.get(group) ?? []), file]);
  }
  return groups;
}

/** Each test right after the file it covers, when both are in `files`. */
function testsAfterSubjects(files: DiffFile[], classes: Map<string, FileClass>): DiffFile[] {
  const paths = new Set(files.map(getFilePath));
  const testsOf = new Map<string, DiffFile[]>();
  for (const file of files) {
    const subject = classes.get(getFilePath(file))?.pairsWith;
    if (subject && paths.has(subject)) {
      testsOf.set(subject, [...(testsOf.get(subject) ?? []), file]);
    }
  }
  const out: DiffFile[] = [];
  for (const file of files) {
    const subject = classes.get(getFilePath(file))?.pairsWith;
    if (subject && paths.has(subject)) {
      continue;
    }
    out.push(file, ...(testsOf.get(getFilePath(file)) ?? []));
  }
  return out;
}

/** Files by review group, each group in sidebar order; in the flat list a test follows the file it covers. */
export function reviewOrder(files: DiffFile[], classes: Map<string, FileClass>, flat: boolean): DiffFile[] {
  const groups = byGroup(files, classes);
  return GROUPS.flatMap(({ id }) => {
    const ordered = orderLikeSidebar(groups.get(id) ?? [], flat);
    return flat ? testsAfterSubjects(ordered, classes) : ordered;
  });
}

export const GROUP_PATH_PREFIX = ':group/';

export function isGroupPath(path: string): boolean {
  return path.startsWith(GROUP_PATH_PREFIX);
}

/** The sidebar tree in review order: one top-level folder per review group, each holding its own file tree. Folders
 * inside keep their real paths, so collapsing `src/` collapses it in every group. */
export function groupedTree(files: DiffFile[], classes: Map<string, FileClass>): TreeNode[] {
  const groups = byGroup(files, classes);
  return GROUPS.filter(({ id }) => (groups.get(id)?.length ?? 0) > 0).map(({ id, label }) => ({
    type: 'dir',
    name: label,
    path: `${GROUP_PATH_PREFIX}${id}`,
    children: sortTree(collapseSingleChildDirs(buildFileTree(groups.get(id) ?? []))),
  }));
}

export interface ClassPrefs {
  order: 'path' | 'review';
  hidden: Set<FileClassName>;
}

/** The diff's files as the page shows them: hidden classes left out, then in path or review order. Without classes
 * (still loading, or none) this is upstream's sidebar order. */
export function arrangeFiles(files: DiffFile[], classes: Map<string, FileClass>, prefs: ClassPrefs, flat: boolean): DiffFile[] {
  if (classes.size === 0) {
    return orderLikeSidebar(files, flat);
  }
  const shown = prefs.hidden.size === 0 ? files : files.filter((file) => {
    const fc = classes.get(getFilePath(file));
    return !fc || !prefs.hidden.has(fc.class);
  });
  return prefs.order === 'review' ? reviewOrder(shown, classes, flat) : orderLikeSidebar(shown, flat);
}
