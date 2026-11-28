import { Eye, EyeOff, Pin, PinOff } from "lucide-react";
import type { Visibility } from "./groups.ts";

export interface ShowControls {
  state: Visibility;
  pinned: boolean;
  onPin: () => void;
  onHide: () => void;
}

/** "Always show" and "Hide" for the open device, in its page header. */
export function ShowButtons({ show }: { show: ShowControls }) {
  const hidden = show.state === "hidden";
  return (
    <div className="show-buttons">
      {!hidden && (show.pinned || show.state === "unused") && (
        <button
          type="button"
          className="icon-button"
          aria-pressed={show.pinned}
          title={show.pinned ? "Stop always showing this device" : "Always show this device, even when it isn’t in use"}
          onClick={show.onPin}
        >
          {show.pinned ? <PinOff size={15} /> : <Pin size={15} />}
          <span>{show.pinned ? "Unpin" : "Always show"}</span>
        </button>
      )}
      <button
        type="button"
        className="icon-button"
        title={hidden ? "Show this device in the list again" : "Hide this device from the list"}
        onClick={show.onHide}
      >
        {hidden ? <Eye size={15} /> : <EyeOff size={15} />}
        <span>{hidden ? "Unhide" : "Hide"}</span>
      </button>
    </div>
  );
}
