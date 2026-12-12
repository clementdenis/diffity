import { describe, expect, it } from 'vitest';
import type { DiffFile, DiffHunk } from '@/lib/diff-parser';
import { applyScope, isFreshFocus, markerNotes, scopeSummary, type Focus, type Marker, type Scope } from '../src/features/annotations/annotations';
import { classMap } from '../src/features/classify/classes';
import { getFilePath } from '../src/lib/diff-utils';

function hunk(oldStart: number, oldCount: number, newStart: number, newCount: number): DiffHunk {
  return { header: '', oldStart, oldCount, newStart, newCount, lines: [] };
}

function makeFile(path: string, hunks: DiffHunk[] = []): DiffFile {
  return { oldPath: path, newPath: path, status: 'modified', additions: 1, deletions: 0, hunks, isBinary: false };
}

const scope = (change: Partial<Scope>): Scope => ({ files: [], hunks: [], classes: [], note: null, agentName: 'Claude', createdAt: '', ...change });

const files = [
  makeFile('src/a.ts', [hunk(1, 3, 1, 4), hunk(40, 2, 41, 5), hunk(90, 1, 96, 0)]),
  makeFile('src/b.ts', [hunk(10, 1, 10, 1)]),
  makeFile('tests/a.test.ts', [hunk(1, 1, 1, 2)]),
  makeFile('src/big.ts'),
];
const classes = classMap([
  { path: 'src/a.ts', class: 'source', reason: '', rule: '' },
  { path: 'src/b.ts', class: 'source', reason: '', rule: '' },
  { path: 'tests/a.test.ts', class: 'test', reason: '', rule: '' },
]);
const paths = (list: DiffFile[]) => list.map(getFilePath);

describe('applyScope', () => {
  it('shows everything without a scope', () => {
    expect(applyScope(files, null, classes)).toBe(files);
  });

  it('keeps named files and classes whole, in diff order', () => {
    const shown = applyScope(files, scope({ files: ['src/b.ts'], classes: ['test'] }), classes);
    expect(paths(shown)).toEqual(['src/b.ts', 'tests/a.test.ts']);
    expect(shown[0]).toBe(files[1]);
  });

  it('keeps only the hunks a range overlaps, on its side', () => {
    const shown = applyScope(files, scope({ hunks: [{ file: 'src/a.ts', side: 'new', start: 44, end: 50 }] }), classes);
    expect(shown.map((f) => f.hunks.map((h) => h.newStart))).toEqual([[41]]);
    const old = applyScope(files, scope({ hunks: [{ file: 'src/a.ts', side: 'old', start: 90, end: 90 }] }), classes);
    expect(old[0].hunks.map((h) => h.oldStart)).toEqual([90]);
  });

  it('a whole file wins over its ranges, and a file without hunks yet stays whole', () => {
    const shown = applyScope(
      files,
      scope({ files: ['src/a.ts'], hunks: [{ file: 'src/a.ts', side: 'new', start: 1, end: 1 }, { file: 'src/big.ts', side: 'new', start: 5, end: 9 }] }),
      classes,
    );
    expect(shown[0].hunks).toHaveLength(3);
    expect(shown[1]).toBe(files[3]);
  });

  it('summarises what it keeps', () => {
    expect(scopeSummary(scope({ files: ['a'], hunks: [{ file: 'b', side: 'new', start: 1, end: 2 }, { file: 'b', side: 'new', start: 5, end: 6 }], classes: ['test'] }))).toBe(
      '1 file, 2 hunks, test',
    );
  });
});

describe('markerNotes', () => {
  const marker = (filePath: string, endLine: number, kind: Marker['kind'], body: string): Marker => ({
    id: body,
    setName: 'walk',
    ordinal: 0,
    filePath,
    side: 'new',
    startLine: endLine - 1,
    endLine,
    kind,
    body,
    agentName: 'Claude',
    createdAt: '',
  });

  it('numbers markers in step order under their last line, flagging risks', () => {
    const notes = markerNotes([marker('a.ts', 5, 'look', 'start here'), marker('b.ts', 9, 'risk', 'unchecked input'), marker('a.ts', 20, 'why', 'cache')]);
    expect(notes.get('a.ts')?.map((n) => [n.line, n.text, n.critical])).toEqual([
      [5, '**1.** start here', false],
      [20, '**3.** **Why:** cache', false],
    ]);
    expect(notes.get('b.ts')?.[0]).toMatchObject({ line: 9, text: '**2.** **Risk:** unchecked input', critical: true });
  });
});

describe('isFreshFocus', () => {
  const focus: Focus = { id: 'f1', file: 'a.ts', side: 'new', line: 3, endLine: null, at: '2026-12-11T10:00:00.000Z' };
  const at = Date.parse(focus.at);

  it('jumps once to a recent request', () => {
    expect(isFreshFocus(focus, new Set(), at + 5_000)).toBe(true);
    expect(isFreshFocus(focus, new Set(['f1']), at + 5_000)).toBe(false);
    expect(isFreshFocus(focus, new Set(), at + 60_000)).toBe(false);
    expect(isFreshFocus(null, new Set(), at)).toBe(false);
  });
});
