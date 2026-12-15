export function LoadingDots() {
  return (
    <div
      aria-hidden="true"
      className="flex gap-[clamp(0.625rem,2.1vh,1.125rem)]"
    >
      <span className="size-[clamp(0.625rem,2.15vh,1.125rem)] rounded-full bg-inactive-indicator motion-safe:animate-loading-dot" />
      <span className="size-[clamp(0.625rem,2.15vh,1.125rem)] rounded-full bg-inactive-indicator motion-safe:animate-loading-dot motion-safe:[animation-delay:500ms] motion-reduce:bg-primary" />
      <span className="size-[clamp(0.625rem,2.15vh,1.125rem)] rounded-full bg-inactive-indicator motion-safe:animate-loading-dot motion-safe:[animation-delay:1000ms]" />
    </div>
  );
}
