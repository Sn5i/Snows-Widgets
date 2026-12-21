# Simpler app (v1.0): design

Approved by Snow on 2026-12-22.

## Why
New users should understand the app without help. Right now rare and technical options sit
next to the everyday ones on every page. The fix: the app does fewer things, and does them well.

## Rule for the whole app
The basics are on screen. Everything else is one click away under "More". Nothing is deleted
except Streamer.bot.

## Changes
1. **Settings.** The main page has Theme, Language, Bar style and Startup. A "More settings"
   button opens the rest, grouped as today: Appearance details, Bar details, Companion,
   Shortcuts, Twitch, Connections (OBS, Remote control), Widget colors and Backup.
2. **Home.** Remove the "Configured widgets" and "Capture backend" boxes.
3. **"+ Add New Widget".** Show it only on Home and Widgets.
4. **Widgets list.** Keep the switch and Open. Delete moves into a "⋯" menu.
5. **Widget pages.** The top shows the live widget and its main options. The look (colors,
   icon, customize), the Companion switch and rare options go under "More options". Drop the
   repeated widget-colors note.
6. **Clipping Studio.** The Video tab shows resolution, frame rate and quality. Encoder,
   codec and format go under "Advanced".
7. **My Clips.** A calmer Delete, and no technical file/codec line.
8. **Streamer.bot.** Remove its widget, the Snow → Streamer.bot connection, its Connections
   blocks and its `sb.action` actions. Keep the local HTTP listener (Stream Deck "Website"
   buttons, scripts), renamed **Remote control**, under More settings › Connections. Old
   configs load cleanly:
   - `streamerbot` widgets are dropped.
   - `sb.action` shortcuts are dropped.
   - The listener's port and key carry over.
9. **OBS popup.** Add pause/resume recording and a replay buffer on/off button. Users choose
   which scenes and audio sources show; all show by default.
10. **Wording.** Shorter, plainer hints.

## Approaches considered
- **Hide behind "More" (chosen).** Nothing is lost, and the first view stays small.
- **Delete rarely used options.** Simpler, but it breaks people who rely on them.
- **A Simple/Advanced switch.** One more setting to explain, and it hides things globally.

## Constraints
- Keep the existing visual style: dark cards, Snow switch and blue accent.
- English and Arabic: new text goes through the same i18n words list.
- No commits. Snow commits.
