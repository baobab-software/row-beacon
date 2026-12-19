import { openUrl } from "@tauri-apps/plugin-opener";
import githubMark from "devicon/icons/github/github-original.svg?url";
import { ExternalLink, LogOut } from "lucide-react";
import { useState } from "react";
import { AccountAvatar } from "../../components/ui/AccountAvatar";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { Feedback } from "../../components/ui/WorkspaceControls";
import { GitHubSignIn } from "../startup/WelcomeScreen";
import type { HubAuthentication } from "../startup/useHubAuthentication";

const card =
  "rounded-xl border border-workspace-border bg-workspace-panel/45 p-4 @min-[42rem]:p-5";

export function AccountSettings({ auth }: { auth: HubAuthentication }) {
  const user = auth.session?.user;
  const [profileError, setProfileError] = useState("");

  if (!user) {
    return (
      <div className={`${card} flex flex-wrap items-start gap-4`}>
        <AccountAvatar size="large" />
        <div className="grid min-w-0 flex-1 basis-52 gap-3">
          <div>
            <h3 className="text-lg font-semibold">You’re not signed in</h3>
            <p className="mt-0.5 text-workspace-secondary">
              Sign in with GitHub to connect your account.
            </p>
          </div>
          <GitHubSignIn auth={auth} compact />
        </div>
      </div>
    );
  }

  const handle = user.githubUsername ? `@${user.githubUsername}` : null;
  const profileUrl = user.githubUsername
    ? `https://github.com/${encodeURIComponent(user.githubUsername)}`
    : null;

  return (
    <>
      {auth.error && <Feedback message={auth.error} error />}
      {auth.notice && <Feedback message={auth.notice} />}
      {profileError && <Feedback message={profileError} error />}
      <div className={card}>
        <h3 className="mb-3 text-base font-semibold">Profile</h3>
        <div className="flex items-center gap-4">
          <AccountAvatar user={user} size="large" />
          <div className="min-w-0 break-words">
            <p className="text-base font-semibold">{user.name}</p>
            {handle && <p className="text-workspace-secondary">{handle}</p>}
            <p className="mt-0.5 text-xs text-workspace-secondary">
              Profile details come from GitHub.
            </p>
          </div>
        </div>
        <div className="mt-5 border-t border-workspace-border pt-4">
          <h3 className="text-base font-semibold">Sign-in method</h3>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <span className="grid size-12 shrink-0 place-items-center rounded-xl border border-workspace-border">
              <img
                src={githubMark}
                className="size-6 brightness-0 [[data-workspace-theme=dark]_&]:invert"
                alt=""
              />
            </span>
            <div className="min-w-0 flex-1 break-words">
              <p className="font-semibold">GitHub</p>
              {handle && <p className="text-workspace-secondary">{handle}</p>}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <span className="rounded-md bg-workspace-emerald/15 px-2 py-1 text-xs text-workspace-text">
                Signed in
              </span>
              {profileUrl && (
                <button
                  type="button"
                  className={secondaryButton}
                  onClick={() => {
                    setProfileError("");
                    void openUrl(profileUrl).catch(() =>
                      setProfileError("Could not open the GitHub profile."),
                    );
                  }}
                >
                  <ExternalLink size={14} aria-hidden="true" /> View GitHub
                  profile
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
      <div className="flex justify-end border-t border-workspace-border pt-3">
        <button
          type="button"
          className={`${secondaryButton} border-workspace-warning/45 disabled:opacity-50`}
          disabled={auth.busy}
          onClick={() => void auth.disconnect()}
        >
          <LogOut size={15} aria-hidden="true" /> Sign out
        </button>
      </div>
    </>
  );
}
