import { describe, expect, it } from "vitest";
import {
  authenticationStatusLabel,
  classifyAuthenticationFailure,
  offlineMessage,
  restoredPhase,
  signInFailedMessage,
  signInTimeoutMessage,
} from "./hubAuthentication";

describe("Hub authentication state", () => {
  it("labels every authentication phase", () => {
    expect(authenticationStatusLabel("idle")).toBe("Continue with GitHub");
    expect(authenticationStatusLabel("connecting")).toBe(
      "Connecting to authentication server…",
    );
    expect(authenticationStatusLabel("waiting")).toBe(
      "Waiting for browser authentication.",
    );
    expect(authenticationStatusLabel("completing")).toBe(
      "Completing authentication…",
    );
    expect(authenticationStatusLabel("authenticated")).toBe("Authenticated");
    expect(authenticationStatusLabel("failed")).toBe(signInFailedMessage);
    expect(authenticationStatusLabel("cancelled")).toBe(
      "GitHub sign-in cancelled.",
    );
    expect(authenticationStatusLabel("timed_out")).toBe(signInTimeoutMessage);
  });

  it("classifies timeouts and connection failures", () => {
    expect(
      classifyAuthenticationFailure({
        code: "AUTHENTICATION_TIMEOUT",
        message: "expired",
        retryable: true,
      }),
    ).toEqual({ phase: "timed_out", message: signInTimeoutMessage });
    expect(
      classifyAuthenticationFailure({
        code: "CONNECTION_REFUSED",
        message: "offline",
        retryable: true,
      }),
    ).toEqual({ phase: "failed", message: offlineMessage });
    expect(classifyAuthenticationFailure(new Error("unexpected"))).toEqual({
      phase: "failed",
      message: signInFailedMessage,
    });
  });

  it("restores saved sessions and reports unavailable servers", () => {
    expect(
      restoredPhase({ session: { user: { id: "u1" } }, unavailable: false }),
    ).toBe("authenticated");
    expect(restoredPhase({ unavailable: true })).toBe("failed");
    expect(restoredPhase({ unavailable: false })).toBe("idle");
  });
});
