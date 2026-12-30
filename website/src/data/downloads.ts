export const repository = 'https://github.com/moiCR/rDM';
export const releasePage = `${repository}/releases/latest`;
export const releaseApi = 'https://api.github.com/repos/moiCR/rDM/releases/latest';
export const changelogUrl = `${repository}/blob/dev/CHANGELOG.md`;
export const privacyUrl = `${repository}/blob/dev/PRIVACY.md`;
export const currentVersion = 'v1.5.0';

export const applications = [
  { label: 'Windows', detail: 'NSIS installer · x64', format: 'installer', icon: 'windows', badge: 'Recommended' },
  { label: 'Windows (MSI)', detail: 'WiX installer · x64', format: 'msi', icon: 'windows', badge: 'Enterprise' },
  { label: 'macOS', detail: 'DMG · Apple Silicon & Intel', format: 'dmg', icon: 'macos', badge: 'Universal' },
  { label: 'Linux', detail: 'AppImage · x64', format: 'appimage', icon: 'linux', badge: 'Portable' },
  { label: 'Debian / Ubuntu', detail: 'DEB · amd64', format: 'deb', icon: 'debian', badge: 'APT' },
] as const;

export const extensions = [
  {
    label: 'Chrome',
    icon: 'chrome',
    detail: 'Download ZIP',
    note: 'Instant capture, media detection & authenticated cookies',
    href: `${releasePage}/download/rdm-chrome.zip`,
  },
  {
    label: 'Firefox',
    icon: 'firefox',
    detail: 'Get on Mozilla Add-ons',
    note: 'Native intercept, YouTube muxing & seamless handoff',
    href: 'https://addons.mozilla.org/es-ES/firefox/addon/rust-download-manager/',
  },
  {
    label: 'Edge',
    icon: 'edge',
    detail: 'Get on Edge Add-ons',
    note: 'One-click browser integration with local loopback security',
    href: 'https://microsoftedge.microsoft.com/addons/detail/rdm-integraci%C3%B3n-del-ges/hejgcgobendmpnddncpcjgjbgjaopcib',
  },
] as const;

export const assetPatterns: Record<string, RegExp> = {
  installer: /-setup\.exe$/i,
  msi: /\.msi$/i,
  dmg: /\.dmg$/i,
  appimage: /\.AppImage$/i,
  deb: /\.deb$/i,
};
