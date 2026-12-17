import { ArrowUpRight, Database, Ellipsis } from "lucide-react";
import { useState } from "react";
import {
  controlFocus,
  NewConnectionButton,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import { Feedback } from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { environments } from "../database/engines";
import { operationMessage } from "../database/service";
import { workspaceHref } from "../workspace/navigation";
import {
  formatActivity,
  getWorkspaceOverview,
  type ConnectionSummary,
} from "../workspace/workspaceState";

function ConnectionLabel({
  connection,
  opening,
  disabled,
  onOpen,
}: {
  connection: ConnectionSummary;
  opening: boolean;
  disabled: boolean;
  onOpen: () => void;
}) {
  const hostname = connection.hostname?.match(
    /^[\p{Letter}\p{Number}._:[\]-]+$/u,
  )?.[0];

  return (
    <div className="flex min-w-0 items-center gap-2.5">
      <span
        title={connection.environment}
        className={`hidden size-8 shrink-0 place-items-center rounded-lg @min-[29rem]:grid ${connection.environment ? environments[connection.environment].style : "bg-workspace-elevated text-workspace-secondary"}`}
      >
        <Database size={17} aria-hidden="true" />
        {connection.environment && (
          <span className="sr-only">{connection.environment}</span>
        )}
      </span>
      <div className="min-w-0">
        <button
          type="button"
          title={`Open ${connection.name} in Data Explorer`}
          disabled={disabled}
          onClick={onOpen}
          className={`block w-fit max-w-full truncate rounded text-left font-semibold text-workspace-emerald underline-offset-2 hover:underline enabled:cursor-pointer disabled:opacity-60 ${controlFocus}`}
        >
          {opening ? `Opening ${connection.name}…` : connection.name}
        </button>
        {hostname && (
          <span
            title={hostname}
            className="block truncate text-[11px] text-workspace-secondary"
          >
            {hostname}
          </span>
        )}
      </div>
    </div>
  );
}

export function RecentConnections({
  connections,
  now,
}: {
  connections: ReturnType<typeof getWorkspaceOverview>["recentConnections"];
  now: Date;
}) {
  const { profiles, showWizard, openConnection } = useDatabaseWorkspace();
  const [openingId, setOpeningId] = useState<string>();
  const [error, setError] = useState<string>();

  async function open(connection: ConnectionSummary) {
    if (openingId) return;
    setOpeningId(connection.id);
    setError(undefined);
    try {
      await openConnection(connection.id);
    } catch (failure) {
      setError(operationMessage(failure, `Could not open ${connection.name}.`));
    } finally {
      setOpeningId(undefined);
    }
  }

  return (
    <section
      aria-labelledby="recent-connections"
      className="min-w-0 rounded-xl border border-workspace-border bg-workspace-card p-3.5 @min-[36rem]:p-[18px]"
    >
      <div className="flex flex-wrap items-start justify-between gap-2.5">
        <div>
          <h2
            id="recent-connections"
            className="text-lg leading-snug font-semibold tracking-[-0.025em]"
          >
            Recent connections
          </h2>
          <p className="mt-1 text-[13px] text-workspace-secondary">
            Your recently used database connections.
          </p>
        </div>
        <a href={workspaceHref("/connections")} className={secondaryButton}>
          View all <ArrowUpRight size={13} aria-hidden="true" />
        </a>
      </div>

      {error && (
        <div className="mt-3">
          <Feedback message={error} error />
        </div>
      )}

      <table
        aria-labelledby="recent-connections"
        className="mt-[18px] w-full table-fixed border-separate border-spacing-0 text-left text-xs"
      >
        <thead className="bg-workspace-elevated/80 text-[10px] font-semibold sm:text-[11px]">
          <tr>
            <th
              scope="col"
              className="w-[42%] rounded-tl-lg border-y border-workspace-border px-2 py-2.5 @min-[36rem]:w-[53%] @min-[36rem]:px-3"
            >
              Connection
            </th>
            <th
              scope="col"
              className="w-[25%] border-y border-workspace-border px-1.5 @min-[36rem]:w-[21%] @min-[36rem]:px-2"
            >
              Type
            </th>
            <th
              scope="col"
              className="border-y border-workspace-border px-1.5 whitespace-nowrap @min-[36rem]:px-2"
            >
              Last used
            </th>
            <th
              scope="col"
              className="w-6 rounded-tr-lg border-y border-workspace-border @min-[36rem]:w-8"
            >
              <span className="sr-only">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {connections.length === 0 && (
            <tr>
              <td colSpan={4}>
                <div className="flex flex-col items-center px-2 py-7 text-center @min-[48rem]:py-9">
                  <span className="grid size-9 place-items-center rounded-xl border border-workspace-border bg-workspace-elevated text-workspace-emerald">
                    <Database size={18} strokeWidth={1.7} aria-hidden="true" />
                  </span>
                  <p className="mt-2.5 text-[13px] font-semibold">
                    No recent connections.
                  </p>
                  <p className="mt-1 text-xs text-workspace-secondary">
                    Connect to a database to get started.
                  </p>
                  <div className="mt-3">
                    <NewConnectionButton />
                  </div>
                </div>
              </td>
            </tr>
          )}
          {connections.map(({ connection, lastUsed }) => (
            <tr key={connection.id}>
              <td className="border-b border-workspace-border/70 px-2 py-2.5 @min-[36rem]:px-3">
                <ConnectionLabel
                  connection={connection}
                  disabled={openingId !== undefined}
                  opening={openingId === connection.id}
                  onOpen={() => void open(connection)}
                />
              </td>
              <td className="border-b border-workspace-border/70 px-1.5 @min-[36rem]:px-2">
                <span
                  title={connection.engine}
                  className="inline-block max-w-full truncate rounded-lg border border-workspace-border bg-workspace-elevated px-1.5 py-1 text-[10px] font-semibold"
                >
                  {connection.engine}
                </span>
              </td>
              <td className="border-b border-workspace-border/70 px-1.5 text-[11px] @min-[36rem]:px-2">
                <time dateTime={new Date(lastUsed).toISOString()}>
                  {formatActivity(lastUsed, now)}
                </time>
              </td>
              <td className="border-b border-workspace-border/70">
                <button
                  type="button"
                  aria-label={`Edit ${connection.name}`}
                  title="Edit connection"
                  onClick={() => {
                    const profile = profiles.find(
                      ({ id }) => id === connection.id,
                    );
                    if (profile) showWizard({ mode: "edit", profile });
                  }}
                  className={`grid size-6 cursor-pointer place-items-center rounded text-workspace-secondary hover:bg-workspace-elevated ${controlFocus}`}
                >
                  <Ellipsis size={14} aria-hidden="true" />
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
