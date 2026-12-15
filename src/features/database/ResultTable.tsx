import type { QueryOutput } from "./types";

export function ResultTable({
  result,
  label,
  columns = result.columns.map((_, index) => index),
}: {
  result: QueryOutput;
  label: string;
  columns?: number[];
}) {
  if (columns.length === 0)
    return (
      <p className="px-4 py-8 text-center text-sm text-workspace-secondary">
        No columns to display.
      </p>
    );
  return (
    <div
      tabIndex={0}
      className="max-h-[min(50dvh,28rem)] overflow-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-workspace-emerald"
    >
      <table
        aria-label={label}
        className="w-full border-separate border-spacing-0 text-left text-xs"
      >
        <thead className="sticky top-0 bg-workspace-elevated">
          <tr>
            <th
              scope="col"
              className="w-10 border-b border-workspace-border px-3 py-2 font-normal text-workspace-muted"
            >
              #
            </th>
            {columns.map((index) => (
              <th
                scope="col"
                key={index}
                className="max-w-85 truncate whitespace-nowrap border-b border-workspace-border px-3 py-2 font-semibold"
                title={result.columns[index]}
              >
                {result.columns[index]}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {result.rows.map((row, index) => (
            <tr
              key={index}
              className="odd:bg-workspace-panel/45 hover:bg-workspace-elevated/65"
            >
              <td className="border-b border-workspace-border/60 px-3 py-1.5 text-workspace-muted">
                {index + 1}
              </td>
              {columns.map((column) => (
                <td
                  key={column}
                  className="max-w-85 truncate whitespace-pre border-b border-workspace-border/60 px-3 py-1.5 font-mono"
                  title={row[column] ?? undefined}
                >
                  {row[column] ?? (
                    <span className="italic text-workspace-muted">NULL</span>
                  )}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {result.rows.length === 0 && (
        <p className="p-6 text-center text-sm text-workspace-secondary">
          No rows returned.
        </p>
      )}
    </div>
  );
}
