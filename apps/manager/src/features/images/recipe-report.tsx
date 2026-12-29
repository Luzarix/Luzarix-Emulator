// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { bytes } from "@/shared/lib/format";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import type { RecipeNote, RecipeReport } from "./recipe-ipc";
import { contents, noteLine } from "./recipe-view";

/** What `layers.check` found: refusals in red with their lines, warnings, then what the layer will hold. */
export function RecipeReportView({ report }: { report: RecipeReport }) {
  return (
    <div className="flex flex-col gap-3 text-[13px]">
      <Notes notes={report.problems} refused />
      <Notes notes={report.warnings} />
      {report.problems.length > 0 ? null : (
        <div className="flex flex-col gap-2.5">
          <p className="text-text-2">
            “{report.name}” will hold, {bytes(report.size_bytes)} of files:
          </p>
          {contents(report).map((part) => (
            <div key={part.label} className="rounded-[14px] border border-white/[0.1] bg-ink/35 px-4 py-3">
              <p className="font-medium">{part.label}</p>
              <ul className="mt-0.5 text-text-2">
                {part.items.map((item) => (
                  <li key={item} className="break-all">
                    {item}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function Notes({ notes, refused = false }: { notes: RecipeNote[]; refused?: boolean }) {
  if (!notes.length) return null;
  return (
    <Alert tone={refused ? "danger" : "warning"} title={refused ? "The recipe cannot be built yet" : "Worth a look"}>
      <ul className="flex flex-col gap-1">
        {notes.map((note) => (
          <li key={noteLine(note)}>{plain(noteLine(note))}</li>
        ))}
      </ul>
    </Alert>
  );
}
