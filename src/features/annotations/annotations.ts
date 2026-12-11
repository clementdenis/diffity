// Fork: markers and the view an agent asks for (src-tauri/src/annotations), as the review view uses them.
import type { DiffFile, DiffHunk } from '@/lib/diff-parser';
import type { GuideNote, Side } from '../../lib/types';
import { getFilePath } from '../../lib/diff-utils';
import type { FileClass } from '../classify/classes';

export type MarkerKind = 'look' | 'why' | 'risk' | 'question';

export interface Marker {
  id: string;
  setName: string;
  ordinal: number;
  filePath: string;
  side: Side;
  startLine: number;
  endLine: number;
  kind: MarkerKind;
  body: string;
  agentName: string;
  createdAt: string;
}

export interface LineRange {
  file: string;
  side: Side;
  start: number;
  end: number;
}

export interface Scope {
  files: string[];
  hunks: LineRange[];
  classes: string[];
  note: string | null;
  agentName: string;
  createdAt: string;
}

export interface Focus {
  id: string;
  file: string;
  side: Side;
  line: number;
  endLine: number | null;
  at: string;
}

export interface ViewState {
  scope: Scope | null;
  focus: Focus | null;
}

const KIND_LABELS: Record<MarkerKind, string> = { look: 'Look', why: 'Why', risk: 'Risk', question: 'Question' };

/** A hunk's lines on one side, as an inclusive range; a side the hunk adds nothing to is its anchor line. */
function hunkSpan(hunk: DiffHunk, side: Side): [number, number] {
  const [start, count] = side === 'old' ? [hunk.oldStart, hunk.oldCount] : [hunk.newStart, hunk.newCount];
  return [start, start + Math.max(count, 1) - 1];
}

function overlaps(hunk: DiffHunk, range: LineRange): boolean {
  const [start, end] = hunkSpan(hunk, range.side);
  return start <= range.end && range.start <= end;
}

/** The files a scope shows: whole files it names or whose class it names, and the hunks its ranges overlap. */
export function applyScope(files: DiffFile[], scope: Scope | null, classes: Map<string, FileClass>): DiffFile[] {
  if (!scope) {
    return files;
  }
  const whole = new Set(scope.files);
  const wantedClasses = new Set(scope.classes);
  const out: DiffFile[] = [];
  for (const file of files) {
    const path = getFilePath(file);
    const cls = classes.get(path)?.class;
    if (whole.has(path) || (cls && wantedClasses.has(cls))) {
      out.push(file);
      continue;
    }
    const ranges = scope.hunks.filter((range) => range.file === path);
    if (ranges.length === 0) {
      continue;
    }
    const hunks = file.hunks.filter((hunk) => ranges.some((range) => overlaps(hunk, range)));
    // A file whose patch comes later has no hunks to pick from yet: keep it whole.
    out.push(file.hunks.length === 0 ? file : { ...file, hunks });
  }
  return out;
}

/** "3 files, 2 hunks, classes test": what a scope keeps, for its banner. */
export function scopeSummary(scope: Scope): string {
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;
  const parts: string[] = [];
  if (scope.files.length > 0) {
    parts.push(count(scope.files.length, 'file'));
  }
  if (scope.hunks.length > 0) {
    parts.push(count(scope.hunks.length, 'hunk'));
  }
  if (scope.classes.length > 0) {
    parts.push(scope.classes.join(', '));
  }
  return parts.join(', ');
}

/** Markers as guide notes, so the diff renders each under its last line, numbered in step order. */
export function markerNotes(markers: Marker[]): Map<string, GuideNote[]> {
  const map = new Map<string, GuideNote[]>();
  markers.forEach((marker, index) => {
    const label = marker.kind === 'look' ? '' : `**${KIND_LABELS[marker.kind]}:** `;
    const note: GuideNote = {
      path: marker.filePath,
      line: marker.endLine,
      side: marker.side,
      // Bold, so Markdown doesn't read "2. …" as a list that starts again at 1.
      text: `**${index + 1}.** ${label}${marker.body}`,
      critical: marker.kind === 'risk',
    };
    map.set(marker.filePath, [...(map.get(marker.filePath) ?? []), note]);
  });
  return map;
}

/** A focus the view should still jump to: new to this page, and recent, so an old one doesn't move a page opened later. */
export function isFreshFocus(focus: Focus | null, seen: ReadonlySet<string>, now: number, maxAgeMs = 30_000): focus is Focus {
  return !!focus && !seen.has(focus.id) && now - Date.parse(focus.at) <= maxAgeMs;
}
