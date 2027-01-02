# AnyGear design language

One visual language for the website and the desktop app. The owner asked for something in the spirit of Vercel's site: mainly black and white, minimalist, futuristic. Inspired by, not copied: no Vercel logos, marks or wording.

The tokens live in `src/styles/tokens.css` and the shared base styles in `src/styles/base.css`. Both the website (`src/web/`) and the desktop app import them. Never hard-code a colour, size or font in a component; use a token.

## Principles

1. **Black, white and grey do the work.** Hierarchy comes from contrast, weight and space, not colour.
2. **Colour means state, never decoration.** Green means connected or done, amber means needs attention, red means failed. Nothing else is coloured.
3. **Lines, not shadows.** Surfaces are separated by 1px borders. Shadows are reserved for things that float above the page: menus, dialogs, toasts.
4. **Technical facts are set in mono.** Device IDs, versions, DPI values, polling rates, keys and commands use Geist Mono. Prose and labels never do.
5. **One futuristic gesture per screen.** A faint grid, crosshair corners on a key panel, or a single scan animation. Pick one per screen and keep everything else quiet.
6. **The device is the hero.** Screens lead with the device and its live state, not with app chrome.

## Theme

Light and dark are both first-class, following the system setting. Dark is the reference: design in dark, then check light. The desktop app adds a manual light, dark or system choice in Settings.

## Colour tokens

| Token | Dark | Light | Use |
|---|---|---|---|
| `--bg` | `#000000` | `#ffffff` | Page background |
| `--bg-raised` | `#0a0a0a` | `#fafafa` | Panels, cards, sidebars |
| `--bg-hover` | `#1a1a1a` | `#f2f2f2` | Hovered rows and controls |
| `--line` | `#262626` | `#e5e5e5` | Borders, dividers |
| `--line-strong` | `#3d3d3d` | `#cfcfcf` | Focused or emphasised borders |
| `--fg` | `#ededed` | `#0a0a0a` | Main text |
| `--fg-muted` | `#a1a1a1` | `#5c5c5c` | Secondary text |
| `--fg-faint` | `#858585` | `#6e6e6e` | Hints, table headings, disabled |
| `--ok` | `#3ecf8e` | `#0f8a5f` | Connected, done, saved |
| `--warn` | `#f5a524` | `#a35f00` | Needs attention, experimental |
| `--fail` | `#ff5a5f` | `#d12f35` | Failed, disconnected with error |

Primary buttons are inverted: `--fg` background with `--bg` text.

## Type

- **Geist Sans** (variable) for everything readable. **Geist Mono** (variable) for technical facts (principle 4).
- Scale, from a 16px base: `--text-xs` 12, `--text-sm` 14, `--text-md` 16, `--text-lg` 20, `--text-xl` 28, `--text-2xl` 40, `--text-display` 48 to 88 fluid.
- Headings are tight: weight 600, letter-spacing −0.04em at display size, −0.02em at `xl`.
- Body line-height 1.6, headings 1.05 to 1.2. Keep prose under 70 characters per line.
- Sentence case everywhere. No all-caps labels.

## Space, shape and layout

- Spacing steps of 4px: `--space-1` 4 up to `--space-10` 128.
- Radius: `--radius-sm` 6px for buttons and inputs, `--radius-md` 10px for panels, `--radius-full` for pills and status dots.
- Website: a 1100px max width, left-aligned text, a faint 64px grid behind the hero only.
- Website homepage (`Home.tsx`, `home.css`): the desktop download comes first. The hero's primary button downloads the installer for the visitor's system straight from the latest release ("Download for Windows"), with how to get past the unsigned-installer warning under it; the browser version is a quiet line at the end, saying it does less. Below the hero sits a real screenshot of the desktop app, then one row per kind of device, each beside a real screen from the app. The pictures in `public/home/` are taken from the app's dev mock (`npx vite --config vite.app.config.ts`, `app.html`, dark theme, 2x) and sit on a dark stage in both themes.
- Desktop app: the app draws its own title bar (brand, search with Ctrl+K, window buttons; macOS keeps its own buttons on the left). Below it, a sidebar with "All devices", devices grouped by type in collapsible groups (Mice and keyboards, Racing and controllers, Sound output, Microphones, Other devices) each with an icon and one live value, and Settings at the bottom. "All devices" is an overview of tiles. A device page opens with a compact header (icon, name, status line, one primary action on the right) followed by setting cards.
- The app on the website (`/app`): the same app, with what only a computer app can do taken away rather than greyed out. The title bar's name links back to the site and a quiet "Get the app" replaces the window buttons; the sidebar ends with a full-width "Add a device" (the browser has to be asked before AnyGear may use a device), and the empty home screen says the same with one primary button. A browser that can't reach devices (Firefox, Safari, any phone) gets one centred message with "Download the app" and "Back to the website" instead of the app frame.
- Only devices in use are listed by default: configurable devices, the default output and microphone, and audio that played or recorded in the last 10 minutes. Everything else sits behind "Show N hidden devices". Any device can be hidden or set to always show from its page header. Search always finds every device.
- Icons come from Lucide, at 1.6 stroke, never decorative: each one names a device type or an action.

## Components (shared vocabulary)

- **Button**: primary (inverted), secondary (`--bg-raised` with a `--line` border), ghost (text only), danger (outlined in `--fail`, only as the second, in-place step of deleting). 36px tall (30px small), `--radius-sm`.
- **Panel**: `--bg-raised`, 1px `--line` border, `--radius-md`. A key panel may carry crosshair corners (principle 5).
- **Status dot**: 8px circle in a state colour, with a soft halo of the same colour while live.
- **Badge**: pill with a `--line` border and `--fg-muted` text; tinted only when it shows a state, such as "Experimental" in `--warn`.
- **Guided panel** (Test this device): a multi-step task takes the place of the section tabs and cards as one wide card, never a pop-up. One question at a time in `--text-lg`, the answer buttons underneath (primary first), progress as quiet text in the card head. Each step moves focus to the card's title. What would be sent is shown whole in a Mono block before any button sends it.
- **Welcome**: shown once, on first open, where the home screen will be: one panel with crosshair corners, "Step n of 3" in quiet text, the step's title in `--text-xl`, two or three sentences, three short bars for progress, then Next (primary) and Skip (ghost), Back once past the first step. The last step ends with Get started (on the website, Add a device first). Never a pop-up, and never shown again after Skip or Get started.
- **Device row**: name in Sans 600, maker in `--fg-muted`, ID in Mono `--fg-faint`.
- **Value control**: setting name on the left, current value in Mono on the right, slider or stepper beneath.
- **Keyboard map**: the keyboard drawn from its own key matrix. Each key carries its label and its value in Mono, and fills from the bottom as deep as its actuation point (the fill glides when it changes). Selected keys get a `--fg` outline; click to select, drag to paint a selection. Settings for the selection sit underneath, never in a pop-up. Keys with a second job carry a small badge (MT, TGL, DKS).
- **Device sections**: a device page is a set of tabs (a large segmented control under the header), one per area: a keyboard has Key travel, Keymap, Lighting, Advanced keys and Settings; a mouse Sensitivity, Buttons and Settings; a wheel Steering, Pedals and Buttons (named "Buttons and lights" when it has rev lights). The last tab opened is remembered per device. In a narrow window the tabs shrink to their words; the bar never shows a scroll bar.
- **Sound device page**: tabs like any other device, for what it has: Output settings, Input settings (the microphone) and EQ. Never one per endpoint: a device with several (a headset with separate game and voice sound) gets a segmented control by name at the top of the tab, opening on the default one.
- **Equaliser**: preset chips, then one upright slider per band with the curve they make drawn behind them in `--fg`, on a line at 0 dB. Headsets with an equaliser of their own and the computer's equaliser for any output look the same; the computer's also has a switch, and the curve fades while it is off. On screen it is called EQ. Where it must be set up first, the tab has one button that does it all and says what will happen, and a computer that can't run one gets a sentence saying what it needs. Never greyed-out sliders.
- **Keymap**: the keyboard map showing what each key does, one layer at a time (a small segmented control picks the layer). A key that is empty on an Fn layer is dashed and shows what it falls through to; a key changed from how the keyboard came carries a small dot, and the legend counts them. The picker sits beside the map (under it when narrow): what the keys do now, "Press a key", Reset, then chips for each kind of key and the choices themselves. Letters, symbols and F-keys are a compact grid of key labels; everything else is a quiet list of names. The current choice is filled.
- **Mouse buttons**: the mouse drawn from above beside a list of its buttons and what each does; clicking either picks a button (the picked one is filled), and the picker sits beside them as on the Keymap tab: Mouse, Keyboard (with "Press a key" and a shortcut builder), Media, DPI and Off. A choice that would leave no left click is disabled and says why.
- **DPI steps**: a small table of up to five steps (DPI, Start, Shift), edited as a draft and written with "Save to mouse", since every save rewrites the mouse's memory; "Now" marks the step the mouse is on. While onboard memory is off, the steps and buttons say so in a dashed note with a button to turn it on.
- **Keyboard screen**: the keyboard's own small screen drawn dot for dot on a dark stage, so what is shown is what the keyboard will show. The picture's choices (Fill or Whole picture, Photo or Logo or text, swap black and white) sit under it, then Show on keyboard.
- **Wheel test views**: live, nothing to save. Pedals are vertical bars with a line at the furthest each has gone and its range under it (green once it has gone from 0% to 100%); the buttons are a grid of numbered keycaps (filled while held, green-edged once they have worked, numbered as games number them) beside a D-pad drawn the same way, with "Start over" in the card head. Rev lights are a row of round lights with a segmented Off/1-5 control and a "Follow the gas pedal" switch; they go off when the tab closes.
- **Wheelbase settings**: rows in cards by what they act on (response, base effects, game effects), each a Value control whose value is also a field for exact numbers; on/off ones are switches and named ones segmented. A wheel's RPM lights are drawn in their own colours on the dark stage; click one to change its colour and when it comes on, or "Pick all". Pedal minimum and maximum sit under the live pedal bars, one column per pedal.
- **Profiles menu**: the last control in a device's header, showing the active profile ("edited" when it has changed since). It opens the page's one floating panel, the only surface with a shadow: the list (click to apply; switching away from edits asks once, in place), export, rename and delete per row, then "Save current settings as", and import. "Original" is how the device was before AnyGear changed it and can't be renamed or deleted. "Import from G HUB" (Logitech mice and wheels, desktop app) takes over the same panel: each profile found is a checkbox row saying what comes over and what is left out, then one Import button. Importing only adds to the list; nothing reaches the device until a profile is applied.
- **Dark stage**: pictures of lit hardware (home cards, the lighting preview) sit on a fixed dark stage in both themes, because a keyboard glows in the dark.
- **Gear card**: the home screen's large card for a configurable device: a picture on a dark stage (a keyboard drawn from its own keys in its current lighting, line drawings for mice and wheels), then name, kind and one live value. Sound devices stay compact tiles.
- **Backlit keys**: a lit keyboard is drawn the way a backlit one looks in the dark: dark keycaps, the colour glowing around and under each key (a soft blur behind the caps) and showing through the legends, with a faint tint on the cap. Brightness sets how strong the glow is; a key that is off stays a dark cap. Never fill whole caps with flat colour. The gear card and the lighting preview use the same look.
- **Lighting preview**: the whole keyboard lit as it is, including its logo and side strips, animated only to show the effect that is on (a live reading, not decoration). In the Custom effect it becomes the canvas: click or drag across keys to paint.
- **Live view**: a wheel turning with the real wheel and pedal bars filling as they are pressed, read about 15 times a second only while that tab is open.
- **DKS track**: four points of a key's travel in a row; a filled dot fires, a bar holds to a hollow end dot. Clicking a point cycles it: tap, longer hold, off.

## Motion

- Durations 120ms (hover, press), 160ms (page and card entrances, `--dur-enter`), 200ms (open, close). Entrances stagger by 20ms at most and never replay on a tab switch (a 100ms fade instead).
- Easing `cubic-bezier(0.2, 0.7, 0.2, 1)`.
- Motion answers an action or marks one moment, such as devices being detected. No looping decoration.
- `prefers-reduced-motion` turns every non-essential animation off.
- One highlight moves between choices instead of each choice switching on and off: the sidebar selection and segmented controls slide to the new choice.
- Groups open and close by height, never by popping. A device plugged in while the app is open slides in and glows once.
- Live readings, such as the level meter under a volume slider, follow the signal linearly. They are data, not decoration. Peaks rise at once and fall away gently.
- A toast shows how long it stays with a thin bar along its bottom edge; pointing at it holds it open. Success draws a check, failure gives one small shake.

## Writing

- Plain words from the user's side: "DPI", "polling rate", "battery", not protocol names.
- Buttons say what happens: "Apply", "Add my device", "Save profile". The confirmation reuses the word: "Applied".
- Errors say what happened and what to do, without apologising: "Your mouse stopped responding. Check it's switched on, then try again."
- Be honest about state. Something unsupported or experimental says so.

## Accessibility floor

- Text contrast at least 4.5:1 in both themes (`--fg-faint` is for non-essential text only).
- Visible keyboard focus: a 2px `--fg` outline with a 2px offset.
- State is never shown by colour alone; it always has a word or icon too.
- Works at 200% zoom and down to 360px wide.
