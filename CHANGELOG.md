All notable changes to rDM are documented in this file.

## v1.5.0

### New Features

* **Global Quick Search.** A new search bar in the top header (or `Ctrl+K`) lets you instantly jump to any download, page, settings tab, or common action without digging through menus.
* **Filter, Sort, and Quick Pause/Resume All.** Your downloads are now ordered newest first by default. On the Downloads page, a new button next to the search bar lets you pause or resume everything at once, while a compact filter menu lets you narrow by status or category, change sorting, and clean up completed items with one click.
* **Smart Categories.** Turn automatic sorting on or off, customize file types and destination folders for categories like Video, Audio, Archives, Programs, and Documents, or assign a category directly when adding or inspecting a download.
* **Download Scheduler.** Pick the days and hours when rDM should run downloads (including overnight windows), set a separate speed limit for scheduled hours, pause automatically outside the window, and choose what happens when the queue finishes — including a cancellable 30-second countdown before closing, sleeping, or shutting down your computer.
* **Refresh Expired Links.** When a download link stops working partway through a large file, you can now paste a fresh link right inside the Download Inspector to keep going without starting over.

### Improvements

* **Morphing Panels Everywhere.** Adding a download, changing settings, inspecting progress, confirming deletions, viewing notification details, and filtering your list now all open with smooth expanding animations directly from the button you clicked.
* **Brand-New App Icon.** rDM has a fresh, crisp icon sized properly across the desktop app, Windows taskbar, browser extensions, and website.
* **Reorganized Settings.** Settings are now split into cleaner, easier-to-browse tabs, including dedicated spaces for Categories and the Scheduler.
* **Redesigned Website.** The official landing page has been rebuilt to match rDM's look and feel with light and dark themes, interactive previews, updated screenshots, and direct downloads for Windows, macOS, and Linux.

### Security

* **Confirmation Before Opening Programs or Scripts.** rDM now asks before launching downloaded executables or scripts (such as installers or batch files) so nothing risky opens by accident.
* **Internet File Tagging on Windows.** Completed downloads are now marked as coming from the internet so Windows can show its usual safety information when you open them.
* **Safer Browser Connection and Cleaner Saved Data.** The bridge between rDM and the browser extension now rejects untrusted websites and remote hosts, saved login cookies and tokens are automatically cleared once a download finishes or is cancelled (and never carried over to a different site when refreshing a link), file names are cleaned more strictly, and internal update and configuration files are protected more tightly.

### Fixes

* **Downloads No Longer Freeze Near the End.** Connections that silently stop sending data are now detected automatically, saved safely, and retried right where they left off instead of staying stuck at 0 B/s. Pausing and cancelling also respond right away even when a server hangs.
* **More Reliable macOS and Linux Installers.** Fixed packaging issues so desktop builds and icons generate cleanly across macOS and Linux.

## v1.4.0

### Improvements

* **Smoother Animations and Redesigned Controls.** Buttons, dropdown menus, confirmation popups, the sidebar, and the window header have been redesigned to feel lighter, more responsive, and smoothly animated across both light and dark modes.
* **Quick Status Notifications.** Small floating notices now pop up to let you know right away when a download finishes, runs into a problem, or when a new version of rDM is ready.
* **Quiet Automatic Updates.** A simple update bar now appears in the sidebar when a newer version is available so you can update with a single click. On Windows, updates now install silently in the background and reopen rDM automatically when finished, without popping up a setup wizard or triggering false antivirus warnings.
* **Cleaner Installers and macOS Support.** App installers have been rebuilt for a simpler, more reliable setup experience on Windows, Linux, and macOS.

### Fixes

* **Fixed Broken Downloads from Protected File Sites.** Capturing downloads from sites that check your browser login or session (such as Workupload) now saves the real file instead of a tiny 4 KB web page.