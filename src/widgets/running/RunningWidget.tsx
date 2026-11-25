import PixelIcon from "../common/PixelIcon";
import type { WidgetProps } from "../types";
import type { LookConfig } from "../common/look";
import Tile from "../common/Tile";

export const POPUP = { w: 360, h: 440 };

export default function RunningWidget(p: WidgetProps<LookConfig>) {
  const size = Math.max(18, Math.round(Math.min(p.instance.w, p.instance.h) * 0.42));
  return (
    <Tile {...p} popup={POPUP} title="Running apps — click to switch">
      <PixelIcon name="running" size={size} />
    </Tile>
  );
}
