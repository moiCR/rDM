import { assetPatterns, releaseApi, repository } from '../data/downloads';

interface ReleaseAsset {
  name: string;
  browser_download_url: string;
}

type DetectedSystem = 'Windows' | 'macOS' | 'Linux' | null;

function isReleaseAsset(value: unknown): value is ReleaseAsset {
  if (typeof value !== 'object' || value === null) return false;
  const asset = value as Record<string, unknown>;
  return (
    typeof asset.name === 'string' &&
    typeof asset.browser_download_url === 'string' &&
    asset.browser_download_url.startsWith(`${repository}/releases/download/`)
  );
}

export function detectSystem(
  userAgent: string,
  platform: string,
  touchPoints: number,
): DetectedSystem {
  if (/Android|iPhone|iPad|iPod/i.test(userAgent) || (platform === 'MacIntel' && touchPoints > 1)) {
    return null;
  }
  if (/Windows/i.test(userAgent)) return 'Windows';
  if (/Macintosh|Mac OS X/i.test(userAgent)) return 'macOS';
  if (/Linux/i.test(userAgent)) return 'Linux';
  return null;
}

function formatForSystem(system: Exclude<DetectedSystem, null>): string {
  switch (system) {
    case 'Windows':
      return 'installer';
    case 'macOS':
      return 'dmg';
    case 'Linux':
      return 'appimage';
  }
}

function configurePrimaryDownload() {
  const system = detectSystem(navigator.userAgent, navigator.platform, navigator.maxTouchPoints);
  const primary = document.querySelector<HTMLAnchorElement>('#primary-download');
  const label = document.querySelector<HTMLElement>('[data-primary-label]');
  if (!system || !primary) return;

  primary.dataset.format = formatForSystem(system);
  primary.setAttribute('aria-label', `Download for ${system}`);
  if (label) {
    label.textContent = `Download for ${system}`;
  }
  for (const icon of document.querySelectorAll<HTMLElement>('[data-primary-icon]')) {
    icon.hidden = icon.dataset.primaryIcon !== system;
  }
}

async function resolveDownloads() {
  try {
    const response = await fetch(releaseApi);
    if (!response.ok) return;
    const release: unknown = await response.json();
    if (typeof release !== 'object' || release === null) return;

    if ('tag_name' in release && typeof release.tag_name === 'string' && release.tag_name.trim()) {
      const tag = release.tag_name.trim();
      for (const badge of document.querySelectorAll<HTMLElement>('[data-release-version]')) {
        badge.textContent = tag;
      }
    }

    if (!('assets' in release) || !Array.isArray(release.assets)) return;
    const assets = release.assets.filter(isReleaseAsset);
    let matched = 0;

    for (const link of document.querySelectorAll<HTMLAnchorElement>('[data-format]')) {
      const format = link.dataset.format ?? '';
      const pattern = assetPatterns[format];
      let asset = assets.find((item) => pattern?.test(item.name));
      if (!asset && format === 'installer') {
        asset = assets.find((item) => /\.exe$/i.test(item.name));
      }
      if (!asset) continue;
      link.href = asset.browser_download_url;
      matched += 1;
    }

    const status = document.getElementById('release-status');
    if (status && matched > 0) {
      status.textContent = 'Direct signed downloads from the latest GitHub release.';
    }
  } catch {
    return;
  }
}

configurePrimaryDownload();
void resolveDownloads();
