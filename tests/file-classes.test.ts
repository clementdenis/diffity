import { describe, expect, it } from 'vitest';
import type { DiffFile } from '@/lib/diff-parser';
import { arrangeFiles, classMap, collapsedByClass, groupedTree, type FileClass } from '../src/features/classify/classes';
import { getFilePath } from '../src/lib/diff-utils';

function makeFile(path: string): DiffFile {
  return { oldPath: path, newPath: path, status: 'modified', additions: 1, deletions: 0, hunks: [], isBinary: false };
}

const fc = (path: string, cls: FileClass['class'], extra: Partial<FileClass> = {}): FileClass => ({ path, class: cls, reason: '', rule: 'test', ...extra });

const classes = classMap([
  fc('README.md', 'docs'),
  fc('pnpm-lock.yaml', 'lockfile'),
  fc('src/b.ts', 'source'),
  fc('src/a.ts', 'source'),
  fc('src/c.ts', 'source', { mechanical: 'whitespace' }),
  fc('tests/a.test.ts', 'test', { pairsWith: 'src/a.ts' }),
  fc('package.json', 'manifest'),
  fc('.github/workflows/ci.yml', 'ci'),
]);
const files = [...classes.keys()].sort().map(makeFile);
const paths = (list: DiffFile[]) => list.map(getFilePath);

describe('arrangeFiles', () => {
  it('puts files in review order, each test after the file it covers in the list', () => {
    const ordered = arrangeFiles(files, classes, { order: 'review', hidden: new Set() }, true);
    expect(paths(ordered)).toEqual([
      'src/a.ts',
      'tests/a.test.ts',
      'src/b.ts',
      '.github/workflows/ci.yml',
      'package.json',
      'README.md',
      'pnpm-lock.yaml',
      'src/c.ts',
    ]);
  });

  it('follows the grouped tree depth first in tree mode', () => {
    const ordered = arrangeFiles(files, classes, { order: 'review', hidden: new Set() }, false);
    expect(paths(ordered).slice(0, 3)).toEqual(['src/a.ts', 'src/b.ts', 'tests/a.test.ts']);
  });

  it('leaves hidden classes out, in either order', () => {
    const hidden = new Set(['lockfile', 'docs'] as const);
    for (const order of ['path', 'review'] as const) {
      const shown = paths(arrangeFiles(files, classes, { order, hidden }, true));
      expect(shown).not.toContain('README.md');
      expect(shown).not.toContain('pnpm-lock.yaml');
      expect(shown).toHaveLength(files.length - 2);
    }
  });

  it('keeps files the classifier has not seen, and upstream order without classes', () => {
    const extra = [...files, makeFile('new.ts')];
    expect(paths(arrangeFiles(extra, classes, { order: 'review', hidden: new Set(['source']) }, true))).toContain('new.ts');
    expect(arrangeFiles(files, new Map(), { order: 'review', hidden: new Set(['docs']) }, true)).toHaveLength(files.length);
  });
});

describe('groupedTree', () => {
  it('makes one folder per review group that has files', () => {
    const tree = groupedTree(files, classes);
    expect(tree.map((node) => node.name)).toEqual(['Read', 'Build & config', 'Dependencies', 'Docs', 'Skim', 'Mechanical']);
    expect(tree.every((node) => node.type === 'dir' && node.path.startsWith(':group/'))).toBe(true);
  });
});

describe('collapsedByClass', () => {
  it('collapses skim and mechanical files only', () => {
    expect(collapsedByClass(classes.get('pnpm-lock.yaml')!)).toBe(true);
    expect(collapsedByClass(classes.get('src/c.ts')!)).toBe(true);
    expect(collapsedByClass(classes.get('src/a.ts')!)).toBe(false);
    expect(collapsedByClass(classes.get('README.md')!)).toBe(false);
  });
});
