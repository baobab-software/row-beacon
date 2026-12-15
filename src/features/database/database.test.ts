import { describe, expect, it } from "vitest";
import { connectionLocation, emptyConfig, engineAvailable } from "./engines";
import { errorCode, operationMessage } from "./service";

describe("connection configuration", () => {
  it("defaults PostgreSQL to verified TLS and bounded timeouts", () => {
    const config = emptyConfig("postgresql");
    expect(config.engine).toBe("postgresql");
    expect(config.port).toBe(5432);
    expect(config.sslMode).toBe("verify-full");
    expect(config.connectionTimeoutMs).toBeGreaterThan(0);
    expect(config.queryTimeoutMs).toBeGreaterThan(0);
    expect(config.readOnly).toBe(false);
  });

  it("formats endpoints without credentials", () => {
    const config = {
      ...emptyConfig("postgresql"),
      host: "db.example.test",
      port: 6432,
      database: "app",
    };
    expect(connectionLocation(config)).toBe("db.example.test:6432/app");
  });

  it("wraps IPv6 hosts in brackets", () => {
    const config = {
      ...emptyConfig("postgresql"),
      host: "2001:db8::1",
      port: 5432,
      database: "app",
    };
    expect(connectionLocation(config)).toBe("[2001:db8::1]:5432/app");
  });

  it("only marks PostgreSQL as available", () => {
    expect(engineAvailable("postgresql")).toBe(true);
    for (const engine of ["mysql", "mariadb", "sqlite", "sqlserver"] as const) {
      expect(engineAvailable(engine)).toBe(false);
    }
  });
});

describe("error presentation", () => {
  it("uses the structured backend message", () => {
    const error = {
      code: "AUTHENTICATION_FAILED",
      message: "The database rejected the supplied credentials.",
      retryable: false,
    };
    expect(operationMessage(error, "fallback")).toBe(error.message);
    expect(errorCode(error)).toBe("AUTHENTICATION_FAILED");
  });

  it("never surfaces a connection URL from an unexpected string", () => {
    const leaked = [
      "postgresql",
      "://",
      "user",
      ":",
      "secret",
      "@localhost/app",
    ].join("");
    expect(
      operationMessage(
        `error connecting to ${leaked}`,
        "The operation failed.",
      ),
    ).toBe("The operation failed.");
  });

  it("falls back for unknown values", () => {
    expect(operationMessage(undefined, "fallback")).toBe("fallback");
    expect(operationMessage({}, "fallback")).toBe("fallback");
    expect(errorCode(new Error("boom"))).toBe("INTERNAL_ERROR");
  });
});
