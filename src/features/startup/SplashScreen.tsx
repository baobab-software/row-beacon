import { RowBeaconLogo } from "../../components/branding/RowBeaconLogo";
import { LoadingDots } from "../../components/loading/LoadingDots";
import type { InitializationState } from "./useAppInitialization";

interface SplashScreenProps {
  initialization: Exclude<InitializationState, { status: "ready" }>;
  onRetry: () => void;
}

export function SplashScreen({ initialization, onRetry }: SplashScreenProps) {
  const isError = initialization.status === "error";

  return (
    <main className="grid h-full place-items-center overflow-hidden bg-background bg-[radial-gradient(ellipse_18rem_15rem_at_50%_37%,color-mix(in_srgb,var(--color-accent)_14%,transparent),transparent_85%)] px-5 text-center select-none">
      <div className="flex -translate-y-[clamp(0.75rem,3.5vh,1.875rem)] flex-col items-center">
        <RowBeaconLogo />
        <div className="mt-[clamp(1rem,3.6vh,2rem)]">
          {isError ? null : <LoadingDots />}
        </div>
        <p
          role="status"
          aria-atomic="true"
          className="mt-[clamp(1.125rem,4.4vh,2.25rem)] text-[clamp(0.9375rem,3.1vh,1.625rem)] leading-tight"
        >
          {initialization.message}
        </p>
        {isError && (
          <button
            type="button"
            autoFocus
            onClick={onRetry}
            className="mt-5 cursor-pointer rounded-md border border-border bg-surface px-4 py-2 text-sm font-semibold text-primary transition-colors hover:border-accent focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-primary motion-reduce:transition-none"
          >
            Retry
          </button>
        )}
      </div>
    </main>
  );
}
