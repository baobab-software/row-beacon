import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowUpRight,
  BookOpen,
  Bug,
  Database,
  FileText,
  FlaskConical,
  GitFork,
  Globe,
  Info,
  Laptop,
  Layers,
  ShieldCheck,
  Users,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import manifest from "../../../package.json";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import { Feedback } from "../../components/ui/WorkspaceControls";

interface Resource {
  label: string;
  description: string;
  icon: LucideIcon;
  href?: string;
}

const repository = "https://github.com/baobab-software/row-beacon";
const resources: Resource[] = [
  {
    label: "Documentation",
    description: "Read the RowBeacon project documentation.",
    icon: BookOpen,
    href: `${repository}#readme`,
  },
  {
    label: "Report an issue",
    description: "Open the project issue tracker.",
    icon: Bug,
    href: `${repository}/issues`,
  },
  {
    label: "Release notes",
    description: "See what changed in recent releases.",
    icon: FileText,
    href: `${repository}/releases`,
  },
  {
    label: "Licenses",
    description: "Third-party license information.",
    icon: ShieldCheck,
  },
];

const project: Resource[] = [
  {
    label: "Source code",
    description: "View the RowBeacon source code on GitHub.",
    icon: GitFork,
    href: repository,
  },
  {
    label: "Project website",
    description: "Visit the official RowBeacon website.",
    icon: Globe,
  },
  {
    label: "Contributing",
    description: "Learn how to contribute to RowBeacon.",
    icon: Users,
  },
  {
    label: "About Tauri",
    description: "Explore the framework behind RowBeacon's desktop app.",
    icon: Info,
    href: "https://tauri.app/",
  },
];

function WorkspaceIllustration() {
  return (
    <div
      aria-hidden="true"
      className="relative hidden min-h-48 items-center justify-center [perspective:640px] @min-[48rem]:flex"
    >
      <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_center,color-mix(in_srgb,var(--color-workspace-emerald)_18%,transparent),transparent_70%)]" />
      <div className="relative h-44 w-[86%] max-w-100 rotate-y-[-13deg] skew-x-[-7deg] overflow-hidden rounded-xl border border-workspace-emerald/45 bg-workspace-background shadow-[5px_4px_0_var(--color-workspace-elevated)]">
        <div className="flex h-5 items-center gap-1 border-b border-workspace-border bg-workspace-elevated px-3">
          {[0, 1, 2].map((dot) => (
            <span
              key={dot}
              className="size-1 rounded-full bg-workspace-emerald/75"
            />
          ))}
        </div>
        <div className="flex h-full text-workspace-emerald">
          <div className="flex w-9 shrink-0 flex-col gap-2.5 border-r border-workspace-border bg-workspace-panel px-2 pt-4">
            {[0, 1, 2, 3].map((line) => (
              <span
                key={line}
                className="h-1 rounded bg-workspace-emerald/30"
              />
            ))}
          </div>
          <div className="flex w-full flex-col gap-2.5 p-3">
            {[
              "w-1/4 bg-fuchsia-400/45",
              "w-3/4 bg-workspace-muted/50",
              "w-1/2 bg-workspace-muted/40",
              "w-1/3 bg-sky-400/30",
            ].map((style) => (
              <span key={style} className={`h-1 rounded ${style}`} />
            ))}
            <div className="mt-1 ml-auto grid w-4/5 grid-cols-4 gap-2 rounded-lg border border-workspace-emerald/35 bg-workspace-card p-2.5">
              {Array.from({ length: 16 }, (_, index) => (
                <span
                  key={index}
                  className={`h-1 rounded ${index < 4 ? "bg-workspace-emerald/70" : "bg-workspace-emerald/30"}`}
                />
              ))}
            </div>
          </div>
        </div>
      </div>
      <div className="absolute bottom-0 left-0 grid size-18 place-items-center rounded-2xl border border-workspace-emerald/25 bg-workspace-elevated text-workspace-emerald @min-[64rem]:size-21">
        <Database size={48} strokeWidth={1.1} />
      </div>
    </div>
  );
}

function ResourcePanel({
  title,
  items,
  onError,
}: {
  title: string;
  items: Resource[];
  onError: () => void;
}) {
  return (
    <section className="min-w-0 rounded-2xl border border-workspace-border bg-workspace-card/65 px-4 py-3 @min-[64rem]:px-5">
      <h3 className="pb-3 text-lg font-semibold">{title}</h3>
      <ul className="divide-y divide-workspace-border border-t border-workspace-border">
        {items.map(({ label, description, icon: Icon, href }) => {
          const row = (
            <>
              <Icon
                size={19}
                strokeWidth={1.7}
                className="shrink-0 text-workspace-secondary"
                aria-hidden="true"
              />
              <span className="min-w-0 flex-1">
                <span className="block text-[13px] font-semibold">{label}</span>
                <span className="block text-xs text-workspace-secondary">
                  {description}
                </span>
              </span>
              {href ? (
                <ArrowUpRight
                  size={16}
                  className="shrink-0"
                  aria-hidden="true"
                />
              ) : (
                <span className="shrink-0 text-[10px] text-workspace-muted">
                  Unavailable
                </span>
              )}
            </>
          );
          const className =
            "flex min-h-12 items-center gap-3 px-1.5 py-2.5 @min-[64rem]:min-h-14";
          return (
            <li key={label}>
              {href ? (
                <a
                  href={href}
                  target="_blank"
                  rel="noreferrer"
                  className={`${className} rounded-md hover:bg-workspace-elevated ${controlFocus}`}
                  onClick={(event) => {
                    if (!isTauri()) return;
                    event.preventDefault();
                    void openUrl(href).catch(onError);
                  }}
                >
                  {row}
                </a>
              ) : (
                <div className={className}>{row}</div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

export function AboutSettings() {
  const [error, setError] = useState(false);
  const facts = [
    { label: "Version", value: `v${manifest.version}`, icon: Laptop },
    {
      label: "Build",
      value: import.meta.env.DEV ? "Development" : "Production",
      icon: FlaskConical,
    },
    {
      label: "Tauri",
      value: `v${manifest.dependencies["@tauri-apps/api"].match(/\d+/)?.[0]}.x`,
      icon: Layers,
    },
  ];

  return (
    <>
      <section
        aria-label="RowBeacon build information"
        className="grid gap-4 rounded-2xl border border-workspace-border bg-workspace-card/65 p-4 @min-[48rem]:grid-cols-[1.15fr_1fr] @min-[64rem]:p-7"
      >
        <div className="self-center">
          <div className="flex items-center gap-3">
            <img
              src="/icons/signal-dark.svg"
              alt=""
              className="h-12 w-auto @min-[64rem]:h-16"
            />
            <div>
              <p className="text-2xl font-semibold tracking-tight @min-[64rem]:text-4xl">
                RowBeacon
              </p>
              <p className="text-[13px] text-workspace-secondary @min-[64rem]:text-base">
                SQL workspace for developers
              </p>
            </div>
          </div>
          <p className="mt-4 max-w-md text-[13px] leading-relaxed @min-[64rem]:text-base">
            A local-first database workspace for exploring data, writing SQL,
            and managing database connections.
          </p>
          <dl className="mt-4 flex flex-wrap gap-2">
            {facts.map(({ label, value, icon: Icon }) => (
              <div
                key={label}
                className="flex items-center gap-1.5 rounded-lg border border-workspace-border bg-workspace-panel px-2.5 py-2 text-xs"
              >
                <Icon
                  size={15}
                  strokeWidth={1.7}
                  className="text-workspace-emerald"
                  aria-hidden="true"
                />
                <dt className="text-workspace-secondary">{label}</dt>
                <dd className="font-semibold">{value}</dd>
              </div>
            ))}
          </dl>
        </div>
        <WorkspaceIllustration />
      </section>
      <div className="grid gap-3 @min-[42rem]:grid-cols-2">
        <ResourcePanel
          title="Resources"
          items={resources}
          onError={() => setError(true)}
        />
        <ResourcePanel
          title="Project information"
          items={project}
          onError={() => setError(true)}
        />
      </div>
      {error && (
        <Feedback message="Could not open the link in your browser." error />
      )}
    </>
  );
}
