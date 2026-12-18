import { errorCode } from "../database/service";

export type AuthenticationPhase =
  | "idle"
  | "connecting"
  | "waiting"
  | "completing"
  | "authenticated"
  | "failed"
  | "cancelled"
  | "timed_out";

export const offlineMessage =
  "Unable to connect to the RowBeacon collaboration server.";
export const signInFailedMessage = "GitHub sign-in failed. Please try again.";
export const signInTimeoutMessage =
  "GitHub sign-in timed out. Please try again.";

export function authenticationStatusLabel(phase: AuthenticationPhase): string {
  switch (phase) {
    case "idle":
      return "Continue with GitHub";
    case "connecting":
      return "Connecting to authentication server…";
    case "waiting":
      return "Waiting for browser authentication.";
    case "completing":
      return "Completing authentication…";
    case "authenticated":
      return "Authenticated";
    case "failed":
      return signInFailedMessage;
    case "cancelled":
      return "GitHub sign-in cancelled.";
    case "timed_out":
      return signInTimeoutMessage;
  }
}

export function classifyAuthenticationFailure(error: unknown): {
  phase: "failed" | "timed_out";
  message: string;
} {
  const code = errorCode(error);
  if (code === "AUTHENTICATION_TIMEOUT") {
    return { phase: "timed_out", message: signInTimeoutMessage };
  }
  if (code === "CONNECTION_REFUSED") {
    return { phase: "failed", message: offlineMessage };
  }
  return { phase: "failed", message: signInFailedMessage };
}

export function restoredPhase(status: {
  session?: unknown;
  unavailable: boolean;
}): AuthenticationPhase {
  if (status.session) return "authenticated";
  if (status.unavailable) return "failed";
  return "idle";
}
