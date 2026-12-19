import { useCallback, useEffect, useRef, useState } from "react";
import { hub, type HubApproval, type Session } from "../collaboration/service";
import { operationMessage } from "../database/service";
import {
  classifyAuthenticationFailure,
  offlineMessage,
  restoredPhase,
  type AuthenticationPhase,
} from "./hubAuthentication";

export function useHubAuthentication(ready: boolean) {
  const [server, setServer] = useState("");
  const [session, setSession] = useState<Session>();
  const [guest, setGuest] = useState(false);
  const [attempt, setAttempt] = useState<HubApproval>();
  const [busy, setBusy] = useState(false);
  const [restoring, setRestoring] = useState(true);
  const [phase, setPhase] = useState<AuthenticationPhase>("idle");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const revision = useRef(0);
  const refreshRequest = useRef(0);
  const entered = useRef(false);
  const polling = useRef<{ id: string; result: Promise<Session | null> }>(
    undefined,
  );

  const refresh = useCallback(async () => {
    const current = revision.current;
    const request = ++refreshRequest.current;
    const isCurrent = () =>
      current === revision.current && request === refreshRequest.current;
    try {
      const saved = await hub.status();
      if (!isCurrent()) return;
      if (saved.origin) setServer(saved.origin);
      if (!saved.unavailable) setSession(saved.session ?? undefined);
      if (saved.session || saved.guest) entered.current = true;
      setGuest(saved.guest || (!saved.session && entered.current));
      setError(saved.unavailable ? offlineMessage : "");
      setPhase(restoredPhase(saved));
    } catch {
      if (isCurrent()) {
        setError(offlineMessage);
        setPhase("failed");
      }
    } finally {
      if (isCurrent()) setRestoring(false);
    }
  }, []);

  useEffect(() => {
    if (!ready) return;
    const timer = window.setTimeout(() => void refresh(), 0);
    return () => {
      window.clearTimeout(timer);
    };
  }, [ready, refresh]);

  useEffect(() => {
    if (!session || busy || attempt) return;
    const validate = () => void refresh();
    window.addEventListener("focus", validate);
    return () => window.removeEventListener("focus", validate);
  }, [attempt, busy, refresh, session]);

  async function start() {
    const current = ++revision.current;
    setError("");
    setNotice("");
    setBusy(true);
    setPhase("connecting");
    try {
      const approval = await hub.start(server);
      if (current !== revision.current) return;
      const result = hub.poll(approval.id);
      polling.current = { id: approval.id, result };
      setAttempt(approval);
      setPhase("waiting");
      const authorized = await result;
      if (current !== revision.current || !authorized) return;
      setPhase("completing");
      entered.current = true;
      setSession(authorized);
      setGuest(false);
      setPhase("authenticated");
    } catch (failure) {
      if (current === revision.current) {
        const classified = classifyAuthenticationFailure(failure);
        setPhase(classified.phase);
        setError(classified.message);
      }
    } finally {
      if (current === revision.current) {
        setAttempt(undefined);
        setBusy(false);
        setRestoring(false);
      }
    }
  }

  async function cancel(asGuest = false) {
    const current = ++revision.current;
    const activeAttempt = attempt;
    const result =
      activeAttempt?.id === polling.current?.id
        ? polling.current?.result
        : undefined;
    setBusy(false);
    setRestoring(false);
    setAttempt(undefined);
    setError("");
    if (asGuest) {
      setNotice("");
      setPhase("idle");
      entered.current = true;
      setGuest(true);
      setSession(undefined);
    } else {
      setNotice("GitHub sign-in cancelled.");
      setPhase("cancelled");
    }
    try {
      if (asGuest) await hub.guest();
      else if (activeAttempt) {
        const cancelled = await hub.cancel(activeAttempt.id);
        if (current !== revision.current) return;
        if (!cancelled && result) {
          try {
            const committed = await result;
            if (current !== revision.current || !committed) return;
          } catch (failure) {
            if (current === revision.current) {
              const classified = classifyAuthenticationFailure(failure);
              setPhase(classified.phase);
              setError(classified.message);
              setNotice("");
            }
            return;
          }
          await refresh();
          if (current === revision.current)
            setNotice(
              "Sign-in completed before cancellation; refreshing session state.",
            );
        }
      }
    } catch (failure) {
      if (current === revision.current)
        setError(
          operationMessage(failure, "Could not save your sign-in preference."),
        );
    }
  }

  async function configure(value: string) {
    const current = ++revision.current;
    setBusy(true);
    setError("");
    setPhase("connecting");
    try {
      const origin = await hub.configure(value);
      if (current !== revision.current) return false;
      setServer(origin);
      setPhase("idle");
      return true;
    } catch (failure) {
      if (current === revision.current) {
        setPhase("failed");
        setError(operationMessage(failure, offlineMessage));
      }
      return false;
    } finally {
      if (current === revision.current) {
        setBusy(false);
        setRestoring(false);
      }
    }
  }

  async function openBrowser() {
    try {
      await hub.openBrowser(attempt?.id);
    } catch {
      setError("Could not open the browser. Please try again.");
    }
  }

  async function disconnect() {
    const current = ++revision.current;
    setBusy(true);
    setError("");
    try {
      const revoked = await hub.disconnect();
      if (current !== revision.current) return;
      setSession(undefined);
      setGuest(true);
      setPhase("idle");
      setNotice(
        revoked
          ? ""
          : "Signed out on this device. The Hub could not confirm session revocation.",
      );
    } catch (failure) {
      if (current === revision.current) {
        setPhase("failed");
        setError(operationMessage(failure, "Could not sign out."));
      }
    } finally {
      if (current === revision.current) setBusy(false);
    }
  }

  return {
    server,
    session,
    guest,
    attempt,
    busy,
    restoring,
    phase,
    error,
    notice,
    start,
    cancel,
    configure,
    openBrowser,
    disconnect,
    refresh,
  };
}

export type HubAuthentication = ReturnType<typeof useHubAuthentication>;
