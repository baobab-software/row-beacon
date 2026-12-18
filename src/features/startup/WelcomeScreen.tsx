import { ArrowRight, TriangleAlert } from "lucide-react";
import { useState } from "react";
import githubMark from "devicon/icons/github/github-original.svg?url";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import { Field, fieldControl } from "../../components/ui/WorkspaceControls";
import { authenticationStatusLabel } from "./hubAuthentication";
import type { HubAuthentication } from "./useHubAuthentication";

const action =
  "flex w-full cursor-pointer items-center justify-center gap-3 px-4 py-2.5 font-semibold transition-colors disabled:cursor-default disabled:opacity-55 motion-reduce:transition-none " +
  controlFocus;
const standardAction = action + " min-h-12 rounded-xl text-base sm:text-lg";
const secondary =
  standardAction +
  " border border-workspace-secondary/85 text-workspace-secondary hover:bg-workspace-elevated";
const sqlRows = [
  { status: "Open", total: 12 },
  { status: "In review", total: 7 },
  { status: "Resolved", total: 4 },
];

export function GitHubSignIn({
  auth,
  onGuest,
  compact = false,
}: {
  auth: HubAuthentication;
  onGuest?: () => void;
  compact?: boolean;
}) {
  const [configured, setConfigured] = useState(false);
  const [draft, setDraft] = useState("");
  const isWelcome = !!onGuest;
  function openConfiguration() {
    setDraft(auth.server);
    setConfigured(true);
  }

  return (
    <div className={isWelcome ? "grid gap-4" : "grid gap-3"}>
      {auth.error && (
        <p
          role="alert"
          className="flex items-center gap-3 rounded-[9px] border border-workspace-destructive/85 bg-workspace-destructive/15 p-3 text-sm text-workspace-text"
        >
          <TriangleAlert
            size={23}
            className="shrink-0 text-workspace-destructive"
            aria-hidden="true"
          />
          {auth.error}
        </p>
      )}
      {auth.notice && (
        <p role="status" className="text-sm text-workspace-secondary">
          {auth.notice}
        </p>
      )}
      {auth.attempt ? (
        <div className="grid gap-3">
          <p role="status" className="text-workspace-secondary">
            {auth.phase === "completing"
              ? authenticationStatusLabel("completing")
              : authenticationStatusLabel("waiting")}
          </p>
          <output
            aria-label="Desktop confirmation code"
            className="rounded-lg border border-workspace-border bg-workspace-background px-4 py-2.5 text-center font-mono text-2xl tracking-widest"
          >
            {auth.attempt.userCode}
          </output>
          <div className="flex flex-wrap justify-center gap-x-6 gap-y-2 text-sm">
            <button
              type="button"
              className={controlFocus + " cursor-pointer text-workspace-accent"}
              onClick={() => void auth.openBrowser()}
            >
              Reopen browser
            </button>
            <button
              type="button"
              className={
                controlFocus + " cursor-pointer text-workspace-secondary"
              }
              onClick={() => void auth.cancel()}
            >
              Cancel sign-in
            </button>
          </div>
        </div>
      ) : configured ? (
        <form
          className="grid gap-3 text-left"
          onSubmit={(event) => {
            event.preventDefault();
            void auth.configure(draft).then((saved) => {
              if (saved) setConfigured(false);
            });
          }}
        >
          <Field label="Collaboration server">
            <input
              className={fieldControl}
              type="url"
              required
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              placeholder="https://hub.example.com"
            />
          </Field>
          <p className="text-sm text-workspace-secondary">
            Use the URL of a RowBeacon server you trust.
          </p>
          <button type="submit" className={secondary} disabled={auth.busy}>
            Test and use server
          </button>
          <button
            type="button"
            className={`${controlFocus} cursor-pointer text-sm text-workspace-secondary ${isWelcome ? "justify-self-start" : "text-center"}`}
            onClick={() => setConfigured(false)}
          >
            Back to sign-in
          </button>
        </form>
      ) : (
        <button
          type="button"
          className={`hover:brightness-105 ${
            isWelcome
              ? action +
                " min-h-[3.375rem] rounded-[9px] bg-[#b9ef74] text-lg text-[#071e14] md:text-xl"
              : compact
                ? "inline-flex min-h-9 w-fit cursor-pointer items-center gap-2 rounded-[9px] bg-workspace-accent px-3.5 py-1.5 text-[13px] font-semibold text-workspace-on-accent disabled:opacity-55 " +
                  controlFocus
                : standardAction +
                  " bg-workspace-accent text-workspace-on-accent"
          }`}
          disabled={auth.busy || auth.restoring}
          onClick={() =>
            auth.server ? void auth.start() : openConfiguration()
          }
        >
          <img
            src={githubMark}
            className={
              isWelcome
                ? "size-7 shrink-0 brightness-0"
                : compact
                  ? "size-4 shrink-0 brightness-0"
                  : "size-6"
            }
            alt=""
          />
          {auth.busy
            ? authenticationStatusLabel("connecting")
            : authenticationStatusLabel("idle")}
        </button>
      )}
      {onGuest && (
        <button
          type="button"
          className={`${controlFocus} inline-flex min-h-10 w-fit cursor-pointer items-center gap-3 rounded-sm py-1.5 text-left text-base text-[#d4e1df] hover:text-white md:text-xl`}
          onClick={onGuest}
        >
          Continue without signing in
          <ArrowRight size={19} className="shrink-0" aria-hidden="true" />
        </button>
      )}
      {!configured &&
        !auth.attempt &&
        (auth.error || (!onGuest && !compact)) && (
          <button
            type="button"
            className={`${controlFocus} w-fit cursor-pointer text-sm text-workspace-secondary hover:text-workspace-text ${isWelcome ? "justify-self-start" : "justify-self-center"}`}
            onClick={openConfiguration}
            disabled={auth.busy}
          >
            Configure server
          </button>
        )}
    </div>
  );
}

function SqlEditorPreview() {
  const keyword = "text-[#c89af8]";
  const expression = "font-semibold text-[#c4ef75]";
  const lines = [
    <>
      <span className={keyword}>SELECT</span> status,{" "}
      <span className={expression}>COUNT</span>(*){" "}
      <span className={keyword}>AS</span> total
    </>,
    <>
      <span className={keyword}>FROM</span> investigations
    </>,
    <>
      <span className={keyword}>GROUP BY</span> status
    </>,
    <>
      <span className={keyword}>ORDER BY</span> total{" "}
      <span className={keyword}>DESC</span>;
    </>,
  ];

  return (
    <figure
      aria-labelledby="welcome-sql-preview"
      className="min-w-0 overflow-hidden rounded-[9px] border border-[#41625e] bg-[#082221] text-[#e2eae9]"
    >
      <figcaption
        id="welcome-sql-preview"
        className="flex h-11 items-center justify-between gap-3 border-b border-[#2b4845] px-4 sm:px-[1.375rem]"
      >
        <span className="font-semibold">SQL Editor</span>
        <span className="text-sm text-[#aabcba]">Preview</span>
      </figcaption>
      <pre className="border-b border-[#2b4845] px-3 py-3.5 font-mono text-[clamp(0.75rem,1.55vw,1.25rem)] leading-[1.5] whitespace-pre-wrap sm:px-5">
        <code>
          {lines.map((line, index) => (
            <span
              key={index}
              className="grid grid-cols-[1.75rem_minmax(0,1fr)] sm:grid-cols-[2.625rem_minmax(0,1fr)]"
            >
              <span aria-hidden="true" className="pl-1.5 text-[#8ba29e]">
                {index + 1}
              </span>
              <span className="border-l border-[#203a37] pl-3 sm:pl-5">
                {line}
              </span>
            </span>
          ))}
        </code>
      </pre>
      <div className="pt-3.5">
        <table className="w-full table-fixed border-collapse text-left text-sm sm:text-base">
          <caption className="sr-only">Example investigation totals</caption>
          <thead className="bg-[#112d2b] text-[#bed0cc]">
            <tr className="border-t border-[#203a37]">
              <th
                scope="col"
                className="w-3/5 px-4 py-1.5 font-semibold sm:px-[1.375rem]"
              >
                status
              </th>
              <th
                scope="col"
                className="border-l border-[#203a37] px-4 py-1.5 font-semibold sm:px-[1.375rem]"
              >
                total
              </th>
            </tr>
          </thead>
          <tbody>
            {sqlRows.map(({ status, total }) => (
              <tr key={status} className="border-t border-[#203a37]">
                <td className="px-4 py-1.5 sm:px-[1.375rem]">{status}</td>
                <td className="border-l border-[#203a37] px-4 py-1.5 tabular-nums sm:px-[1.375rem]">
                  {total}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  );
}

export function WelcomeScreen({ auth }: { auth: HubAuthentication }) {
  return (
    <main className="h-full overflow-auto rounded-b-2xl bg-[#051d1d] px-[clamp(1.25rem,6vw,5rem)] [scrollbar-color:#3f5d57_transparent] [scrollbar-width:thin]">
      <div className="mx-auto grid min-h-full max-w-[34rem] content-center items-center gap-[clamp(2rem,4vw,3.25rem)] pt-[clamp(1.5rem,6vh,3rem)] pb-[clamp(2rem,10vh,5.25rem)] min-[880px]:max-w-[65.25rem] min-[880px]:grid-cols-[minmax(0,24fr)_minmax(0,38fr)] min-[1200px]:translate-x-3.5">
        <section
          aria-labelledby="welcome-title"
          className="min-w-0 min-[880px]:-translate-y-2.5"
        >
          <img
            src="/icons/signal-dark.svg"
            className="-mt-2 mb-2 h-auto w-[5rem] sm:w-[5.875rem]"
            width={136}
            height={120}
            alt=""
          />
          <h1
            id="welcome-title"
            className="text-[clamp(2.25rem,4vw,3rem)] leading-[1.02] font-bold tracking-[-0.02em]"
          >
            Welcome to <br />
            RowBeacon
          </h1>
          <p className="mt-4 text-base text-[#d4e1df] md:text-lg">
            Your workspace for SQL and investigations.
          </p>
          <div className="mt-[clamp(1.75rem,4.5vw,2.75rem)]">
            <GitHubSignIn auth={auth} onGuest={() => void auth.cancel(true)} />
          </div>
        </section>
        <SqlEditorPreview />
      </div>
    </main>
  );
}
