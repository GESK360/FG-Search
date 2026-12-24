import type { MatchOccurrence } from "../types";

interface OverviewRulerProps {
  occurrences: MatchOccurrence[];
  activeOccIndex: number;
  onJump: (occIndex: number) => void;
}

export function OverviewRuler({
  occurrences,
  activeOccIndex,
  onJump,
}: OverviewRulerProps) {
  if (occurrences.length === 0) return null;

  return (
    <div
      className="relative h-full w-3 shrink-0 border-l border-slate-200 bg-slate-100/90"
      title={`共 ${occurrences.length} 处命中，点击刻度跳转`}
    >
      {occurrences.map((occ) => {
        const isActive = occ.occIndex === activeOccIndex;
        const topPct = Math.max(0.5, Math.min(99, occ.normalizedPos * 100));
        return (
          <button
            key={occ.occIndex}
            type="button"
            onClick={() => onJump(occ.occIndex)}
            title={`#${occ.occIndex + 1} ${occ.snippetMatch}`}
            style={{ top: `${topPct}%` }}
            className={[
              "absolute left-0 w-full -translate-y-1/2 cursor-pointer transition-all",
              isActive
                ? "z-10 h-1.5 bg-orange-500 shadow-xs"
                : "h-1 bg-indigo-500/70 hover:h-1.5 hover:bg-indigo-700",
            ].join(" ")}
          />
        );
      })}
    </div>
  );
}
