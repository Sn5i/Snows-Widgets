import type { EditorProps } from "../types";
import type { RunningConfig } from "./types";
import { Check, LookFields, Section, TextField } from "../common/Fields";

export default function RunningEditor({ name, config, onChange }: EditorProps<RunningConfig>) {
  return (
    <div className="space-y-5">
      <Section title="Identity">
        <TextField label="Name" value={name} onChange={(v) => onChange({ name: v })} />
        <Check
          label="Enable live window previews"
          checked={config.showPreviews !== false}
          onChange={(v) => onChange({ config: { ...config, showPreviews: v } })}
        />
        <p className="text-xs text-zinc-500">
          Lists programs that have a window open. Click a row to switch to it; the ✕ asks it to close.
        </p>
      </Section>
      <LookFields config={config} set={(patch) => onChange({ config: { ...config, ...patch } })} />
    </div>
  );
}
