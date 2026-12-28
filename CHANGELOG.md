All notable changes to rDM are documented in this file.

## v1.4.0

### Improvements

* **Smoother Animations and Redesigned Controls.** Buttons, dropdown menus, confirmation popups, the sidebar, and the window header have been redesigned to feel lighter, more responsive, and smoothly animated across both light and dark modes.
* **Quick Status Notifications.** Small floating notices now pop up to let you know right away when a download finishes, runs into a problem, or when a new version of rDM is ready.
* **Quiet Automatic Updates.** A simple update bar now appears in the sidebar when a newer version is available so you can update with a single click. On Windows, updates now install silently in the background and reopen rDM automatically when finished, without popping up a setup wizard or triggering false antivirus warnings.
* **Cleaner Installers and macOS Support.** App installers have been rebuilt for a simpler, more reliable setup experience on Windows, Linux, and macOS.

### Fixes

* **Fixed Broken Downloads from Protected File Sites.** Capturing downloads from sites that check your browser login or session (such as Workupload) now saves the real file instead of a tiny 4 KB web page.

## v1.3.2

### Fixes

* **KDE Plasma Duplicate Titlebar.** Requested client-side window decorations (`WindowDecorations::Client`) with a transparent surface on Linux so KDE Plasma (KWin) no longer draws a native server-side titlebar above rDM's custom titlebar, and gated Linux window controls and drag handlers on active client-side decorations.
* **Linux Rounded Window Corners.** Configured a `12px` client-side window corner radius with theme-matched borders across light and dark modes, aligned the root layout, titlebar, close-button hover state, and modal backdrops to the window's active corner radii (keeping corners square when tiled or maximized), and removed redundant inner page and sidebar backgrounds that overlapped the rounded corners on GNOME and KDE.
