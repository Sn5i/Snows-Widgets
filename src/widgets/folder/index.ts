import type { WidgetDefinition } from "../types";
import { defaultFolderConfig, type FolderConfig } from "./types";
import FolderWidget from "./FolderWidget";
import FolderPopup from "./FolderPopup";
import FolderEditor from "./FolderEditor";
import { FolderCard } from "../common/Cards";

export const folderWidget: WidgetDefinition<FolderConfig> = {
  type: "folder",
  label: "App Folder",
  description:
    "A glass folder on your taskbar that holds apps, shortcuts and URLs. Hover for the list, right-click for Open All.",
  icon: "📁",
  // free-floating size (80px tile + 12px padding on each side); docked tiles are sized by Rust
  defaultSize: { w: 104, h: 104 },
  defaultName: "New Folder",
  defaultConfig: defaultFolderConfig,
  Component: FolderWidget,
  Popup: FolderPopup,
  Editor: FolderEditor,
  Card: FolderCard,
};
