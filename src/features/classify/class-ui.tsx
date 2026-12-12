// Fork: the class badge on sidebar rows and the class items of the sidebar's "…" menu.
import { useMemo } from 'react';
import { MenuItem, MenuLabel, MenuSeparator } from '../../components/ui/popover';
import { cn } from '../../lib/cn';
import { CLASSES, MECHANICAL_LABELS, groupOf } from './classes';
import { setClassPrefs, toggleHiddenClass, useClassStore, useFileClass } from './use-file-classes';

const SHORT: Record<string, string> = {
  source: '',
  test: 'test',
  migration: 'migration',
  ci: 'ci',
  build: 'build',
  config: 'config',
  manifest: 'deps',
  docs: 'docs',
  lockfile: 'lock',
  generated: 'gen',
  vendored: 'vendor',
  binary: 'bin',
};

/** A small tag naming the file's class, with the reason in its tooltip. Source files get none unless mechanical. */
export function ClassBadge(props: { path: string }) {
  const fc = useFileClass(props.path);
  if (!fc) {
    return null;
  }
  const label = fc.mechanical ? (fc.mechanical === 'whitespace' ? 'ws' : fc.mechanical) : SHORT[fc.class];
  if (!label) {
    return null;
  }
  const group = groupOf(fc);
  const muted = group === 'skim' || group === 'mechanical';
  const title = [
    fc.mechanical ? `${fc.class}, ${MECHANICAL_LABELS[fc.mechanical]}` : fc.class,
    fc.reason,
    fc.pairsWith ? `tests ${fc.pairsWith}` : null,
  ].filter(Boolean).join(' · ');
  return (
    <span title={title} className={cn('shrink-0 rounded px-1 text-[10px] leading-4 border border-border', muted ? 'text-text-muted' : 'text-text-secondary')}>
      {label}
    </span>
  );
}

/** Order, per-class visibility and "Collapse skim", for the classes present in the diff. */
export function ClassMenuItems(props: { close: () => void }) {
  const { close } = props;
  const classes = useClassStore((s) => s.classes);
  const order = useClassStore((s) => s.order);
  const hidden = useClassStore((s) => s.hidden);
  const collapseSkim = useClassStore((s) => s.collapseSkim);
  const present = useMemo(() => {
    const counts = new Map<string, number>();
    for (const fc of classes.values()) {
      counts.set(fc.class, (counts.get(fc.class) ?? 0) + 1);
    }
    return CLASSES.filter((c) => counts.has(c.id)).map((c) => ({ ...c, count: counts.get(c.id) ?? 0 }));
  }, [classes]);
  if (classes.size === 0) {
    return null;
  }
  return (
    <>
      <MenuSeparator />
      <MenuLabel>Order files by</MenuLabel>
      <MenuItem label="Path" checked={order === 'path'} onSelect={() => { setClassPrefs({ order: 'path' }); close(); }} />
      <MenuItem label="Review order" title="Source and tests first, then build, dependencies, docs; skim and mechanical changes last" checked={order === 'review'} onSelect={() => { setClassPrefs({ order: 'review' }); close(); }} />
      <MenuItem label="Collapse skim files" title="Start lockfiles, generated, vendored, binary and mechanical changes collapsed" checked={collapseSkim} onSelect={() => setClassPrefs({ collapseSkim: !collapseSkim })} />
      <MenuSeparator />
      <MenuLabel>Show</MenuLabel>
      {present.map((c) => (
        <MenuItem key={c.id} label={c.label} hint={String(c.count)} checked={!hidden.includes(c.id)} onSelect={() => toggleHiddenClass(c.id)} />
      ))}
    </>
  );
}
