# Armada View

[Open the editable Figcraft design](Armada%20View.figcraft). The **Armada View** flow starts on the selected game's artwork, with one sliders icon in the bottom-right corner. Tap it to open Apps, Performance, and Settings over the artwork. Tap the × in the same corner to close the sheet without pausing or switching the game. App launches and performance readings are examples, not live operations.

| Game view | Ambient after inactivity |
| --- | --- |
| ![Outer Wilds artwork with one Controls button](game.png) | ![Dim Outer Wilds logo on black, with no controls](ambient.png) |

[Interaction research and design decisions](interaction-research.md)

[Try the control editors in a browser](editors.html). The standalone file supports continuous RGB sliders, dragging individual fan points, and filtering a list of twelve compatibility tools. It runs locally without a server. No change reaches the device.

| Apps | Performance | Settings |
| --- | --- | --- |
| ![A touch grid of Plasma applications with their installed icons](apps.png) | ![Frame rate, 1% low, and a twelve-second frame-time history](performance.png) | ![Six groups of Armada Control settings](settings.png) |

## Display and touch

The game view uses 620 × 540 design units. At 2× it matches the AYN Thor's 1240 × 1080 lower panel. Open and Close share the bottom-right 64 × 64 units, flush with both screen edges. Only the top and left edges of the button have a visible outline. Main sheets and settings pages are 484 units tall. Their top edge stays just below the 56-unit status strip, even on a page with only one setting. Detail pages put Back at bottom left and Close at bottom right. Pickers and confirmations open over the current page. Dismiss them before leaving it. Only the fan graph expands to the full lower panel; its corner buttons stay put.

The grid, pulse, and sliders icons switch between Apps, Performance, and Settings. A light tile marks the active tool, and the heading names it. Performance also names the selected metric section beside its icons. Keep accessible names and selected or checked states in the native controls. Binary settings keep their label and show state through the thumb position rather than repeating “On” or “Off.” Actions with consequences keep their text. Activate on release inside the target. Never take focus from the main display.

## Screen states

- **Game** shows the local Steam hero full bleed. Use the game logo when available and the name or app ID otherwise. Without artwork, retain the game title on a dark field. [No game selected](no-game.png) has its own prompt. All three game states show the official sail without a wordmark. The opposite corner shows local time and remaining battery charge. The example reads 21:41 and 72%. In the native UI, follow the system clock format and omit unavailable charge rather than showing zero. Hide both readings in ambient mode.
- **Apps** lists launchable entries from the user's Plasma application menu, including desktop entries exported by Flatpak. Respect Plasma's visibility rules, localized names, and category assignments. Deduplicate **All categories** by desktop entry ID, even when an app appears in more than one category. The example catalog contains 16 local entries. It is not an allowlist.
- **Browse** shows the 16 sample apps in a four-column alphabetical grid. Each 140 × 80 touch target contains the installed icon and its name, with no card behind them. The [category chooser](categories.png) lists nonempty categories. A filtered grid starts in the same top-left slot. For larger catalogs, scroll the grid while the header and footer stay fixed. Reset the scroll position when the category changes. Wrap or truncate long labels without shrinking the touch area. Use a generic application icon if the theme cannot resolve one.
- **Launch** activates the selected desktop entry on the bottom display. Use the desktop entry ID, not the visible label or an interpolated shell command. [Launch feedback](launch.png) names the app. On success, the app owns the lower display. When the user returns, restore the category and scroll position. Never open the app on the game display as a fallback.
- **Launch failed** offers **Try again** for the same entry and **Back to Apps**. An [empty catalog](empty.png) explains where applications come from. It does not depend on whether a game is running.
- **Performance** opens on frame pacing. Tap **CPU & GPU**, **Memory**, or **Battery** for device detail without leaving the game. The [metric reference](performance.md) explains each reading, its source, and what to show when it is unavailable.
- **Settings** groups Armada Control into game profiles, power profiles, cooling, input and lights, displays, and system. Open a group to edit a sample value or preview a confirmation. The corner × returns to the artwork. Device information stays read-only under **Displays**. The [Armada Control audit](armada-control.md) maps each feature to a location and records device gates, Steam dependencies, and prototype limits.
- **Ambient** replaces the resting game view after 60 seconds by default. Show the selected game's dim grayscale logo on black, or pure black if there is no logo. A tap anywhere restores the game view and consumes that tap. It does not also open Controls or launch an app. Use the **Preview ambient wake** flow to see this without waiting.
- **Starting**, **Waiting**, **No secondary display**, **Output dark**, and **Suspended** replace the whole view. These frames document the host state. They do not request that a powered-off panel wake to display a message.

## Assets

The white sail uses the original paths from [`armada-mark-white.svg`](https://github.com/armada-os/armada/blob/main/.github/assets/armada-mark-white.svg). The dark palette uses Armada's website colors, including `#0B0B0C`, `#151517`, `#3A3A3F`, and `#F5F5F5`. The *Outer Wilds* example uses the Steam library hero and title for app `753640`. Load artwork from the user's library rather than shipping the example. The launcher icons come from the desktop entries in the local Plasma menu. The design uses Breeze and the application-provided icons, including FigCraft's Flatpak icon. Resolve icons from the user's theme at runtime rather than bundling the example catalog.
