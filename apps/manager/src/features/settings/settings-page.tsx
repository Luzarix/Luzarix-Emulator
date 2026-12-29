// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { PageBody } from "@/shared/ui/page-body";
import { PageHead } from "@/shared/ui/page-head";
import { Lamp } from "@/shared/ui/status";
import { AccessSection } from "../access/access-section";
import type { Library } from "../devices/use-library";
import { problemText } from "../devices/readiness";
import { GoogleServicesSection } from "../google/google-services-section";
import { GeneralCard } from "./general-card";
import { LimitsCard } from "./limits-card";

/** Where devices and images are, whether devices can start, and what else may use the emulator. */
export function SettingsPage({ library }: { library: Library }) {
  const { overview } = library;
  if (!overview) return null;
  const { ready, problems } = overview.runtime;
  return (
    <section className="flex h-full flex-col">
      <PageHead title="Settings">
        {ready ? (
          <span className="inline-flex items-center gap-2 text-foreground">
            <Lamp hue="success" /> Ready to run devices
          </span>
        ) : (
          "Folders, limits and access"
        )}
      </PageHead>
      <PageBody>
        {!ready && (
          <Alert tone="warning" title="Devices cannot start yet" className="mb-4">
            <ul>
              {problems.map((problem) => (
                <li key={problem.id}>{plain(problemText(problem))}</li>
              ))}
            </ul>
          </Alert>
        )}
        <div className="grid max-w-[1920px] items-start gap-4 min-[1080px]:grid-cols-2 min-[1640px]:grid-cols-3">
          <div className="grid gap-4">
            <GeneralCard library={library} overview={overview} />
            <LimitsCard />
          </div>
          {/* In a very wide window each of the two has a column of its own. */}
          <div className="grid gap-4 min-[1640px]:contents">
            <AccessSection devices={overview.devices} />
            <GoogleServicesSection library={library} />
          </div>
        </div>
      </PageBody>
    </section>
  );
}
