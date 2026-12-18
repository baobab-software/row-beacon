import { UserRound } from "lucide-react";
import { useState } from "react";
import type { HubUser } from "../../features/collaboration/service";

const avatarSizes = {
  small: { container: "size-8 text-[11px]", icon: 16 },
  large: { container: "size-16 text-xl", icon: 28 },
};

function AvatarImage({ src }: { src: string }) {
  const [status, setStatus] = useState<"loading" | "loaded" | "failed">(
    "loading",
  );

  if (status === "failed") return null;

  return (
    <img
      src={src}
      alt=""
      referrerPolicy="no-referrer"
      className={`absolute inset-0 size-full object-cover ${status === "loading" ? "invisible" : ""}`}
      onLoad={() => setStatus("loaded")}
      onError={() => setStatus("failed")}
    />
  );
}

export function AccountAvatar({
  user,
  size,
}: {
  user?: HubUser;
  size: keyof typeof avatarSizes;
}) {
  const { container, icon } = avatarSizes[size];
  const initials = user
    ? (user.name.trim() || user.githubUsername || "")
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => Array.from(word)[0] ?? "")
        .join("")
        .toUpperCase()
    : "";

  return (
    <span
      aria-hidden="true"
      className={`relative grid shrink-0 place-items-center overflow-hidden rounded-full bg-workspace-emerald/15 font-semibold text-workspace-text ${container}`}
    >
      {initials || <UserRound size={icon} />}
      {user?.avatarUrl && (
        <AvatarImage
          key={user.id + "/" + user.avatarUrl}
          src={user.avatarUrl}
        />
      )}
    </span>
  );
}
