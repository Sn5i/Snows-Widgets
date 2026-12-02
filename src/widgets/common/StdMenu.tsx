import PixelIcon from "./PixelIcon";
import { useState } from "react";
import { api } from "../../lib/api";
import type { PopupProps } from "../types";
import { useAppState } from "../../lib/store";
import { pinAction } from "./bar";

/** Right-click menu shared by the simple widgets: Edit / Re-align / Delete. */
export default function StdMenu({
  instance,
  close,
  editLabel = "Settings…",
}: Pick<PopupProps<unknown>, "instance" | "close"> & { editLabel?: string }) {
  const [confirm, setConfirm] = useState(false);
  const settings = useAppState()?.settings;
  const pin = settings ? pinAction(settings, instance as PopupProps<unknown>["instance"]) : null;
  const box = "h-full w-full rounded-xl border border-snow-ink/10 shadow-2xl";
  const bg = { background: "var(--snow-panel)" };

  if (confirm) {
    return (
      <div className={`${box} flex flex-col justify-between p-3`} style={bg}>
        <div className="text-sm font-semibold text-snow-ink">Delete “{instance.name}”?</div>
        <div className="flex gap-2">
          <button
            onClick={() => setConfirm(false)}
            className="h-8 flex-1 rounded-lg bg-snow-ink/10 text-sm text-snow-ink hover:bg-snow-ink/15"
          >
            Cancel
          </button>
          <button
            onClick={() => api.deleteWidget(instance.id)}
            className="h-8 flex-1 rounded-lg bg-red-600 text-sm font-medium text-white hover:bg-red-500"
          >
            Delete
          </button>
        </div>
      </div>
    );
  }

  const Item = ({
    icon,
    label,
    danger,
    onClick,
  }: {
    icon: string;
    label: string;
    danger?: boolean;
    onClick: () => void;
  }) => (
    <button
      onClick={onClick}
      className={`flex h-8 w-full items-center gap-2.5 rounded-md px-3 text-left text-[13px] transition hover:bg-snow-ink/10 ${
        danger ? "text-red-400" : "text-snow-ink"
      }`}
    >
      <span className="w-4 text-center">
        <PixelIcon name={icon} size={16} />
      </span>
      {label}
    </button>
  );

  return (
    <div className={`${box} p-1.5`} style={bg}>
      <Item
        icon="settings"
        label={editLabel}
        onClick={() => {
          api.editWidget(instance.id);
          close();
        }}
      />
      {pin && (
        <Item
          icon="pin"
          label={pin.label}
          onClick={() => {
            pin.run();
            close();
          }}
        />
      )}
      <div className="my-1 h-px bg-snow-ink/10" />
      <Item icon="trash" label="Delete" danger onClick={() => setConfirm(true)} />
    </div>
  );
}
