// Fork: what an agent set on the review view: its markers, rendered inline and stepped through with n / p, and the
// banner of the scope it narrowed the diff to.
import { useEffect, useMemo, useRef, type ReactNode } from 'react';
import { toast } from 'sonner';
import { cn } from '../../lib/cn';
import { errorMessage } from '../../lib/api';
import { buttonGhost } from '../../components/ui/button-styles';
import { SparkleIcon } from '../../components/ui/icon';
import { GuideNotesContext } from '../guide/guide-notes';
import { focusGuideLine } from '../guide/guide-focus';
import { StepControls, useStepper } from '../guide/guide-stepper';
import { isFreshFocus, markerNotes, scopeSummary, type Marker } from './annotations';
import { clearMarkers, clearScope, useMarkers, useViewRefresh, useAgentViewState } from './use-annotations';

/** Focus requests already jumped to, so a remount doesn't jump again. */
const seenFocus = new Set<string>();

function isTyping(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable);
}

function goToMarker(marker: Marker) {
  focusGuideLine({ path: marker.filePath, line: marker.startLine, endLine: marker.endLine, side: marker.side });
}

const bar = 'flex items-center gap-2.5 h-9 shrink-0 px-5 border-b border-border-muted bg-bg-secondary text-xs text-text-secondary';

export function ClaudeViewLayer(props: { sessionId: string | null; children: ReactNode }) {
  const { sessionId, children } = props;
  useViewRefresh(sessionId);
  const { data: markers = [] } = useMarkers(sessionId);
  const { data: view } = useAgentViewState(sessionId);
  const notes = useMemo(() => (markers.length > 0 ? markerNotes(markers) : null), [markers]);
  const stepper = useStepper(markers.length, (index) => goToMarker(markers[index]));
  const stepRef = useRef(stepper);
  stepRef.current = stepper;

  const focus = view?.focus ?? null;
  useEffect(() => {
    if (isFreshFocus(focus, seenFocus, Date.now())) {
      seenFocus.add(focus.id);
      focusGuideLine({ path: focus.file, line: focus.line, endLine: focus.endLine ?? undefined, side: focus.side });
    }
  }, [focus]);

  useEffect(() => {
    if (markers.length === 0) {
      return;
    }
    const handler = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || (event.key !== 'n' && event.key !== 'p') || isTyping(event.target)) {
        return;
      }
      event.preventDefault();
      stepRef.current.step(event.key === 'n' ? 1 : -1);
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [markers.length]);

  const run = (action: () => Promise<void>) => () => void action().catch((err) => toast.error(errorMessage(err)));
  const scope = view?.scope ?? null;
  const active = stepper.active !== null ? markers[stepper.active] : null;

  return (
    <GuideNotesContext.Provider value={notes}>
      {sessionId && scope && (
        <div role="status" className={bar}>
          <SparkleIcon size="sm" className="text-claude shrink-0" />
          <span className="truncate">
            <span className="font-medium text-text">Scoped by {scope.agentName}</span>: {scopeSummary(scope)}
            {scope.note && <span className="text-text-muted"> · {scope.note}</span>}
          </span>
          <span className="flex-1" />
          <button onClick={run(() => clearScope(sessionId))} className={cn(buttonGhost, 'h-6 px-2 text-xs shrink-0')}>
            Show all files
          </button>
        </div>
      )}
      {sessionId && markers.length > 0 && (
        <div className={bar}>
          <SparkleIcon size="sm" className="text-claude shrink-0" />
          <span className="font-medium text-text shrink-0">Markers</span>
          <span className="truncate text-text-muted">{active ? active.setName : markers[0].setName}</span>
          <span className="flex-1" />
          <span className="flex items-center gap-0.5 shrink-0" title="n / p">
            <StepControls stepper={stepper} count={markers.length} idleLabel={`${markers.length} · press n`} noun="marker" />
          </span>
          <button onClick={run(() => clearMarkers(sessionId))} className={cn(buttonGhost, 'h-6 px-2 text-xs shrink-0')}>
            Clear
          </button>
        </div>
      )}
      {children}
    </GuideNotesContext.Provider>
  );
}
