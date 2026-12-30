import dashboard from '../assets/screenshots/dashboard.png';
import downloads from '../assets/screenshots/downloads.png';
import newDownload from '../assets/screenshots/new-download.png';
import filter from '../assets/screenshots/filter.png';
import settingsCategories from '../assets/screenshots/settings-categories.png';
import settingsScheduler from '../assets/screenshots/settings-scheduler.png';
import notifications from '../assets/screenshots/notifications.png';

export interface ShowcaseSlide {
  id: string;
  image: ImageMetadata;
  label: string;
  tag: string;
  title: string;
  description: string;
  alt: string;
}

export const showcaseSlides: ShowcaseSlide[] = [
  {
    id: 'dashboard',
    image: dashboard,
    label: 'Overview',
    tag: 'Dashboard',
    title: 'Everything at a glance.',
    description: 'Engine status, global speed limit, active tasks, and a 365-day download heatmap.',
    alt: 'rDM 1.4.0 dashboard showing engine status Ready, Unlimited speed limit, active tasks, transfer card, and 365-day download history.',
  },
  {
    id: 'downloads',
    image: downloads,
    label: 'Downloads',
    tag: 'Workspace',
    title: 'A quiet, focused queue.',
    description: 'Balanced titlebar with centered search, quick pause/resume-all, and context-aware filters.',
    alt: 'rDM downloads workspace with centered search bar, pause-all button, and filter button.',
  },
  {
    id: 'new-download',
    image: newDownload,
    label: 'New Download',
    tag: 'Morph Modal',
    title: 'Drop a URL. Go.',
    description: 'Category auto-assignment, custom headers & cookies, checksums, and built-in yt-dlp media fetch.',
    alt: 'rDM New Download morph modal showing URL field, destination folder, category selector, Advanced toggle, and yt-dlp Fetch media button.',
  },
  {
    id: 'filter',
    image: filter,
    label: 'Filter & Sort',
    tag: 'Popover',
    title: 'Slice your queue instantly.',
    description: 'Filter by status or category, sort newest-first, and run batch actions with one click.',
    alt: 'rDM Filter and sort morph popover with Status, Category, and Sort by selects plus circular batch action icon buttons.',
  },
  {
    id: 'categories',
    image: settingsCategories,
    label: 'Categories',
    tag: 'Auto-Route',
    title: 'Every file lands in the right folder.',
    description: 'Toggleable categories with custom extensions and destination folders for Video, Audio, Archives, Programs, and more.',
    alt: 'rDM Settings Categories tab showing master auto-organize toggle and individual switches for Video, Audio, Archives, Programs, and Documents.',
  },
  {
    id: 'scheduler',
    image: settingsScheduler,
    label: 'Scheduler',
    tag: 'Automation',
    title: 'Downloads on your clock.',
    description: 'Set active windows (including overnight), pick days of the week, cap speeds, or run power actions when finished.',
    alt: 'rDM Settings Scheduler tab with active window time inputs, Mon-Sun day pills, pause outside window toggle, and scheduled speed limit.',
  },
  {
    id: 'notifications',
    image: notifications,
    label: 'Notifications',
    tag: 'Inbox',
    title: 'Signal without the noise.',
    description: 'Track completed files, error logs, and signed releases with in-app changelogs in one calm inbox.',
    alt: 'rDM Notifications view showing an empty calm inbox ready for download events, error logs, and updates.',
  },
];
