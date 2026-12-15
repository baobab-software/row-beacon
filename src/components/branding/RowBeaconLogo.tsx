export function RowBeaconLogo() {
  return (
    <h1 className="flex w-[clamp(12rem,min(36vw,54vh),23.5rem)] flex-col items-center">
      <img
        src="/icons/signal-dark.svg"
        alt=""
        width={136}
        height={120}
        className="h-auto w-[57%]"
      />
      <img
        src="/logos/wordmark-dark.svg"
        alt="RowBeacon"
        width={362}
        height={82}
        className="-mt-[clamp(0.625rem,2.8vh,1.5rem)] h-auto w-full"
      />
    </h1>
  );
}
