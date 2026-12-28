export const repository = 'https://github.com/moiCR/rDM';
export const releasePage = `${repository}/releases/latest`;
export const releaseApi = 'https://api.github.com/repos/moiCR/rDM/releases/latest';

export const applications = [
  { label: 'Windows', detail: 'NSIS installer · x64', format: 'installer', icon: 'windows' },
  { label: 'Windows (MSI)', detail: 'WiX installer · x64', format: 'msi', icon: 'windows' },
  { label: 'Linux', detail: 'AppImage · x64', format: 'appimage', icon: 'linux' },
  { label: 'Debian / Ubuntu', detail: 'DEB · amd64', format: 'deb', icon: 'debian' },
] as const;

export const extensions = [
  { label: 'Chrome', icon: 'chrome', detail: 'Download ZIP', href: `${releasePage}/download/rdm-chrome.zip` },
  { label: 'Firefox', icon: 'firefox', detail: 'Get on Mozilla Add-ons', href: 'https://addons.mozilla.org/es-ES/firefox/addon/rust-download-manager/' },
  { label: 'Edge', icon: 'edge', detail: 'Get on Edge Add-ons', href: 'https://microsoftedge.microsoft.com/addons/detail/rdm-integraci%C3%B3n-del-ges/hejgcgobendmpnddncpcjgjbgjaopcib' },
] as const;

export const assetPatterns: Record<string, RegExp> = {
  installer: /-setup\.exe$/i,
  msi: /\.msi$/i,
  appimage: /\.AppImage$/i,
  deb: /\.deb$/i,
};
