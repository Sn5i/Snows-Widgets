import { widgetLook } from "../lib/glass";
import { useAppState } from "../lib/store";
import { registry } from "./registry";

/** Rendered inside each widget window: looks up its instance and renders the matching module. */
export default function WidgetHost({ id }: { id: string }) {
  const state = useAppState();
  if (!state) return null;
  const instance = state.widgets.find((w) => w.id === id);
  if (!instance) return null;
  const def = registry[instance.type];
  if (!def) return null;
  const Comp = def.Component;
  return (
    <div
      data-custom-look={instance.config.customLook ? "on" : undefined}
      style={{ ...widgetLook(instance.config), width: "100%", height: "100%" }}
    >
      <Comp instance={instance} settings={state.settings} />
    </div>
  );
}
