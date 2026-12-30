const SPRING = 'cubic-bezier(0.22, 1, 0.36, 1)';
const MORPH_MS = 320;

interface MorphSession {
  dialog: HTMLElement;
  panel: HTMLElement;
  trigger: HTMLElement | null;
  onClose?: () => void;
}

let activeMorph: MorphSession | null = null;
const prefersReducedMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

function setTheme(theme: 'dark' | 'light') {
  const root = document.documentElement;
  if (theme === 'light') {
    root.dataset.theme = 'light';
  } else {
    delete root.dataset.theme;
  }
  localStorage.setItem('rdm-theme', theme);
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta) {
    meta.content = theme === 'light' ? '#f0f4fa' : '#070708';
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-theme-toggle]')) {
    btn.setAttribute('aria-label', theme === 'light' ? 'Switch to dark theme' : 'Switch to light theme');
    const sun = btn.querySelector<HTMLElement>('[data-theme-icon="sun"]');
    const moon = btn.querySelector<HTMLElement>('[data-theme-icon="moon"]');
    if (sun) sun.hidden = theme !== 'light';
    if (moon) moon.hidden = theme === 'light';
  }
}

function toggleTheme() {
  const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
  setTheme(next);
}

function initTheme() {
  const current = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
  setTheme(current);
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-theme-toggle]')) {
    btn.addEventListener('click', toggleTheme);
  }
}

function computeFlip(fromRect: DOMRect, toRect: DOMRect) {
  const fromCx = fromRect.left + fromRect.width / 2;
  const fromCy = fromRect.top + fromRect.height / 2;
  const toCx = toRect.left + toRect.width / 2;
  const toCy = toRect.top + toRect.height / 2;
  const dx = fromCx - toCx;
  const dy = fromCy - toCy;
  const sx = Math.max(0.18, fromRect.width / Math.max(1, toRect.width));
  const sy = Math.max(0.18, fromRect.height / Math.max(1, toRect.height));
  return { dx, dy, sx, sy };
}

function openMorph(
  dialog: HTMLElement,
  panel: HTMLElement,
  trigger: HTMLElement | null,
  onReady?: () => void,
  onClose?: () => void,
) {
  if (activeMorph && activeMorph.dialog !== dialog) {
    closeMorph(true);
  }

  activeMorph = { dialog, panel, trigger, onClose };
  dialog.hidden = false;
  panel.style.transition = 'none';
  panel.style.transform = '';
  panel.style.opacity = '';
  panel.style.borderRadius = '';

  const targetRect = panel.getBoundingClientRect();
  dialog.dataset.open = 'true';
  document.body.style.overflow = 'hidden';

  if (trigger && !prefersReducedMotion()) {
    const sourceRect = trigger.getBoundingClientRect();
    const sourceRadius = getComputedStyle(trigger).borderRadius || '18px';
    const { dx, dy, sx, sy } = computeFlip(sourceRect, targetRect);
    panel.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(${sx}, ${sy})`;
    panel.style.opacity = '0.45';
    panel.style.borderRadius = sourceRadius;
    void panel.offsetWidth;
    panel.style.transition = `transform ${MORPH_MS}ms ${SPRING}, opacity 200ms ease, border-radius ${MORPH_MS}ms ${SPRING}`;
    panel.style.transform = 'translate3d(0, 0, 0) scale(1, 1)';
    panel.style.opacity = '1';
    panel.style.borderRadius = '22px';
  } else if (!prefersReducedMotion()) {
    panel.style.transform = 'translate3d(0, 12px, 0) scale(0.96)';
    panel.style.opacity = '0';
    void panel.offsetWidth;
    panel.style.transition = `transform 260ms ${SPRING}, opacity 200ms ease`;
    panel.style.transform = 'translate3d(0, 0, 0) scale(1)';
    panel.style.opacity = '1';
  }

  if (onReady) {
    requestAnimationFrame(onReady);
  }
}

function closeMorph(instant = false) {
  if (!activeMorph) return;
  const { dialog, panel, trigger, onClose } = activeMorph;
  activeMorph = null;
  document.body.style.overflow = '';

  const finish = () => {
    dialog.hidden = true;
    dialog.dataset.open = 'false';
    panel.style.transition = '';
    panel.style.transform = '';
    panel.style.opacity = '';
    panel.style.borderRadius = '';
    if (onClose) onClose();
    if (trigger && trigger.isConnected) {
      trigger.focus({ preventScroll: true });
    }
  };

  if (instant || prefersReducedMotion()) {
    finish();
    return;
  }

  dialog.dataset.open = 'false';
  const currentRect = panel.getBoundingClientRect();

  if (trigger && trigger.isConnected) {
    const destRect = trigger.getBoundingClientRect();
    const inViewport = destRect.bottom > 0 && destRect.top < window.innerHeight;
    if (inViewport) {
      const destRadius = getComputedStyle(trigger).borderRadius || '18px';
      const { dx, dy, sx, sy } = computeFlip(destRect, currentRect);
      panel.style.transition = `transform 240ms ${SPRING}, opacity 180ms ease, border-radius 240ms ${SPRING}`;
      panel.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(${sx}, ${sy})`;
      panel.style.opacity = '0';
      panel.style.borderRadius = destRadius;
      window.setTimeout(finish, 240);
      return;
    }
  }

  panel.style.transition = `transform 220ms ${SPRING}, opacity 180ms ease`;
  panel.style.transform = 'translate3d(0, 10px, 0) scale(0.96)';
  panel.style.opacity = '0';
  window.setTimeout(finish, 220);
}

function initHeroTabs() {
  const track = document.querySelector<HTMLElement>('[data-hero-tabs]');
  const indicator = document.querySelector<HTMLElement>('[data-hero-indicator]');
  const captionTitle = document.querySelector<HTMLElement>('[data-hero-caption-title]');
  const captionDesc = document.querySelector<HTMLElement>('[data-hero-caption-desc]');
  const captionTag = document.querySelector<HTMLElement>('[data-hero-caption-tag]');
  const expandBtn = document.querySelector<HTMLButtonElement>('[data-hero-expand]');
  if (!track || !indicator) return;

  const buttons = Array.from(track.querySelectorAll<HTMLButtonElement>('[data-hero-tab]'));
  const slides = Array.from(document.querySelectorAll<HTMLElement>('[data-hero-slide]'));
  let currentId = buttons[0]?.dataset.heroTab ?? '';

  const moveIndicator = (btn: HTMLButtonElement) => {
    const trackRect = track.getBoundingClientRect();
    const btnRect = btn.getBoundingClientRect();
    const x = btnRect.left - trackRect.left + track.scrollLeft - 4;
    indicator.style.width = `${btnRect.width}px`;
    indicator.style.transform = `translate3d(${x}px, 0, 0)`;
  };

  const select = (id: string) => {
    currentId = id;
    for (const btn of buttons) {
      const active = btn.dataset.heroTab === id;
      btn.setAttribute('aria-selected', active ? 'true' : 'false');
      if (active) {
        moveIndicator(btn);
        btn.scrollIntoView({ behavior: 'smooth', inline: 'nearest', block: 'nearest' });
      }
    }
    for (const slide of slides) {
      const active = slide.dataset.heroSlide === id;
      slide.dataset.active = active ? 'true' : 'false';
      if (active) {
        if (captionTitle) captionTitle.textContent = slide.dataset.title ?? '';
        if (captionDesc) captionDesc.textContent = slide.dataset.description ?? '';
        if (captionTag) captionTag.textContent = slide.dataset.tag ?? '';
      }
    }
    if (expandBtn) {
      expandBtn.dataset.lightboxOpen = id;
    }
  };

  for (const btn of buttons) {
    btn.addEventListener('click', () => select(btn.dataset.heroTab ?? ''));
  }

  window.addEventListener('resize', () => {
    const activeBtn = buttons.find((b) => b.dataset.heroTab === currentId);
    if (activeBtn) moveIndicator(activeBtn);
  });

  if (buttons[0]) {
    requestAnimationFrame(() => select(buttons[0].dataset.heroTab ?? ''));
  }
}

function initLightbox() {
  const dialog = document.querySelector<HTMLElement>('[data-lightbox-dialog]');
  const panel = dialog?.querySelector<HTMLElement>('.morph-panel');
  const img = dialog?.querySelector<HTMLImageElement>('[data-lightbox-img]');
  const label = dialog?.querySelector<HTMLElement>('[data-lightbox-label]');
  const title = dialog?.querySelector<HTMLElement>('[data-lightbox-title]');
  const desc = dialog?.querySelector<HTMLElement>('[data-lightbox-desc]');
  const dots = Array.from(dialog?.querySelectorAll<HTMLButtonElement>('[data-lightbox-dot]') ?? []);
  const items = Array.from(document.querySelectorAll<HTMLElement>('[data-hero-slide]')).map((el) => {
    const sourceImg = el.querySelector('img');
    return {
      id: el.dataset.heroSlide ?? '',
      src: sourceImg?.currentSrc || sourceImg?.src || '',
      alt: sourceImg?.alt || '',
      label: el.dataset.label ?? '',
      title: el.dataset.title ?? '',
      description: el.dataset.description ?? '',
    };
  });

  if (!dialog || !panel || !img || items.length === 0) return;

  let index = 0;

  const renderSlide = (idx: number) => {
    index = (idx + items.length) % items.length;
    const item = items[index];
    img.src = item.src;
    img.alt = item.alt;
    if (label) label.textContent = item.label;
    if (title) title.textContent = item.title;
    if (desc) desc.textContent = item.description;
    for (const [i, dot] of dots.entries()) {
      dot.setAttribute('aria-pressed', i === index ? 'true' : 'false');
    }
  };

  const openById = (id: string, trigger: HTMLElement | null) => {
    const found = items.findIndex((item) => item.id === id);
    renderSlide(found >= 0 ? found : 0);
    openMorph(dialog, panel, trigger);
  };

  document.addEventListener('click', (event) => {
    const target = event.target as HTMLElement | null;
    const opener = target?.closest<HTMLElement>('[data-lightbox-open]');
    if (!opener) return;
    openById(opener.dataset.lightboxOpen ?? '', opener);
  });

  dialog.querySelector('[data-lightbox-prev]')?.addEventListener('click', () => renderSlide(index - 1));
  dialog.querySelector('[data-lightbox-next]')?.addEventListener('click', () => renderSlide(index + 1));
  for (const dot of dots) {
    dot.addEventListener('click', () => renderSlide(Number(dot.dataset.lightboxDot ?? 0)));
  }
  dialog.querySelector('[data-morph-close]')?.addEventListener('click', () => closeMorph());
  dialog.querySelector('.morph-backdrop')?.addEventListener('click', () => closeMorph());

  document.addEventListener('keydown', (event) => {
    if (activeMorph?.dialog !== dialog) return;
    if (event.key === 'ArrowLeft') renderSlide(index - 1);
    if (event.key === 'ArrowRight') renderSlide(index + 1);
  });

  (window as unknown as { __rdmOpenLightbox?: (id: string, trigger: HTMLElement | null) => void }).__rdmOpenLightbox =
    openById;
}

function initCommandPalette() {
  const dialog = document.querySelector<HTMLElement>('[data-palette-dialog]');
  const panel = dialog?.querySelector<HTMLElement>('.morph-panel');
  const input = dialog?.querySelector<HTMLInputElement>('[data-palette-input]');
  const empty = dialog?.querySelector<HTMLElement>('[data-palette-empty]');
  const items = Array.from(dialog?.querySelectorAll<HTMLButtonElement>('[data-palette-item]') ?? []);
  if (!dialog || !panel || !input) return;

  let selectedIdx = 0;

  const visibleItems = () => items.filter((item) => !item.hidden);

  const highlight = (idx: number) => {
    const list = visibleItems();
    if (list.length === 0) return;
    selectedIdx = (idx + list.length) % list.length;
    for (const [i, item] of list.entries()) {
      item.dataset.selected = i === selectedIdx ? 'true' : 'false';
      if (i === selectedIdx) {
        item.scrollIntoView({ block: 'nearest' });
      }
    }
  };

  const filter = () => {
    const q = input.value.trim().toLowerCase();
    let count = 0;
    for (const item of items) {
      const hay = `${item.dataset.title ?? ''} ${item.dataset.keywords ?? ''} ${item.dataset.group ?? ''}`.toLowerCase();
      const match = !q || hay.includes(q);
      item.hidden = !match;
      item.dataset.selected = 'false';
      if (match) count += 1;
    }
    if (empty) empty.hidden = count > 0;
    highlight(0);
  };

  const execute = (item: HTMLButtonElement) => {
    const action = item.dataset.action ?? '';
    const value = item.dataset.value ?? '';
    closeMorph(true);
    if (action === 'scroll') {
      document.querySelector(value)?.scrollIntoView({ behavior: 'smooth' });
    } else if (action === 'theme') {
      toggleTheme();
    } else if (action === 'lightbox') {
      const opener = (window as unknown as { __rdmOpenLightbox?: (id: string, trigger: HTMLElement | null) => void })
        .__rdmOpenLightbox;
      opener?.(value, null);
    } else if (action === 'link') {
      window.open(value, '_blank', 'noopener,noreferrer');
    }
  };

  const open = (trigger: HTMLElement | null) => {
    input.value = '';
    filter();
    openMorph(dialog, panel, trigger, () => input.focus({ preventScroll: true }));
  };

  document.addEventListener('click', (event) => {
    const target = event.target as HTMLElement | null;
    const opener = target?.closest<HTMLElement>('[data-palette-open]');
    if (!opener) return;
    open(opener);
  });

  document.addEventListener('keydown', (event) => {
    const mod = event.ctrlKey || event.metaKey;
    if (mod && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (activeMorph?.dialog === dialog) {
        closeMorph();
      } else {
        const defaultTrigger = document.querySelector<HTMLElement>('[data-palette-open]');
        open(defaultTrigger);
      }
      return;
    }
    if (event.key === 'Escape' && activeMorph) {
      event.preventDefault();
      closeMorph();
    }
  });

  input.addEventListener('input', filter);
  input.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      highlight(selectedIdx + 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      highlight(selectedIdx - 1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const target = visibleItems()[selectedIdx];
      if (target) execute(target);
    }
  });

  for (const item of items) {
    item.addEventListener('click', () => execute(item));
  }

  dialog.querySelector('[data-morph-close]')?.addEventListener('click', () => closeMorph());
  dialog.querySelector('.morph-backdrop')?.addEventListener('click', () => closeMorph());
}

function initSegmentsDemo() {
  const container = document.querySelector<HTMLElement>('[data-segments-demo]');
  if (!container) return;

  const fills = Array.from(container.querySelectorAll<HTMLElement>('[data-seg-fill]'));
  const speedEl = container.querySelector<HTMLElement>('[data-seg-speed]');
  const pctEl = container.querySelector<HTMLElement>('[data-seg-pct]');
  const statusEl = container.querySelector<HTMLElement>('[data-seg-status]');
  const toggleBtn = container.querySelector<HTMLButtonElement>('[data-seg-toggle]');
  const replayBtn = container.querySelector<HTMLButtonElement>('[data-seg-replay]');

  const rates = fills.map((_, i) => 0.8 + ((i * 37) % 13) * 0.09);
  const progress = fills.map((_, i) => (i % 3 === 0 ? 100 : 12 + ((i * 19) % 58)));
  let running = !prefersReducedMotion();

  const render = () => {
    let sum = 0;
    let active = 0;
    for (let i = 0; i < fills.length; i += 1) {
      const value = Math.min(100, progress[i]);
      fills[i].style.width = `${value.toFixed(1)}%`;
      fills[i].dataset.done = value >= 100 ? 'true' : 'false';
      sum += value;
      if (value < 100) active += 1;
    }
    const pct = sum / fills.length;
    if (pctEl) pctEl.textContent = `${pct.toFixed(1)}%`;
    const allDone = active === 0;
    if (statusEl) {
      statusEl.textContent = allDone ? 'Completed' : running ? 'Downloading' : 'Paused';
      statusEl.style.color = allDone
        ? 'var(--rdm-completed)'
        : running
          ? 'var(--rdm-downloading)'
          : 'var(--rdm-paused)';
    }
    if (speedEl) {
      if (allDone || !running) {
        speedEl.textContent = '0 B/s';
      } else {
        const mbps = active * 5.2 + Math.sin(performance.now() / 420) * 4.5;
        speedEl.textContent = `${Math.max(12.4, mbps).toFixed(1)} MB/s`;
      }
    }
    if (toggleBtn) {
      const pauseIcon = toggleBtn.querySelector<HTMLElement>('[data-icon="pause"]');
      const playIcon = toggleBtn.querySelector<HTMLElement>('[data-icon="play"]');
      if (pauseIcon) pauseIcon.hidden = !running || allDone;
      if (playIcon) playIcon.hidden = running && !allDone;
    }
  };

  const reset = () => {
    for (let i = 0; i < progress.length; i += 1) {
      progress[i] = (i * 7) % 18;
    }
    running = true;
    render();
  };

  toggleBtn?.addEventListener('click', () => {
    const allDone = progress.every((p) => p >= 100);
    if (allDone) {
      reset();
      return;
    }
    running = !running;
    render();
  });
  replayBtn?.addEventListener('click', reset);

  render();
  if (prefersReducedMotion()) return;

  window.setInterval(() => {
    if (!running) return;
    let changed = false;
    for (let i = 0; i < progress.length; i += 1) {
      if (progress[i] < 100) {
        progress[i] = Math.min(100, progress[i] + rates[i] * 1.15);
        changed = true;
      }
    }
    if (changed) render();
    else {
      running = false;
      render();
    }
  }, 160);
}

function initInteractiveBento() {
  for (const sw of document.querySelectorAll<HTMLButtonElement>('[data-demo-switch]')) {
    sw.addEventListener('click', () => {
      const next = sw.getAttribute('aria-checked') !== 'true';
      sw.setAttribute('aria-checked', next ? 'true' : 'false');
    });
  }

  for (const pill of document.querySelectorAll<HTMLButtonElement>('[data-day-pill]')) {
    pill.addEventListener('click', () => {
      const next = pill.getAttribute('aria-pressed') !== 'true';
      pill.setAttribute('aria-pressed', next ? 'true' : 'false');
      const count = document.querySelectorAll('[data-day-pill][aria-pressed="true"]').length;
      const badge = document.querySelector<HTMLElement>('[data-scheduler-badge]');
      if (badge) {
        badge.textContent = count > 0 ? `Active · ${count} days` : 'Inactive';
        badge.style.color = count > 0 ? 'var(--rdm-completed)' : 'var(--rdm-muted)';
      }
    });
  }
}

function initRevealAndSpotlight() {
  const reveals = document.querySelectorAll<HTMLElement>('.reveal');
  if ('IntersectionObserver' in window && !prefersReducedMotion()) {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            observer.unobserve(entry.target);
          }
        }
      },
      { threshold: 0.12, rootMargin: '0px 0px -40px 0px' },
    );
    for (const el of reveals) observer.observe(el);
  } else {
    for (const el of reveals) el.classList.add('is-visible');
  }

  for (const card of document.querySelectorAll<HTMLElement>('.rdm-card')) {
    card.addEventListener('pointermove', (event) => {
      const rect = card.getBoundingClientRect();
      card.style.setProperty('--mx', `${event.clientX - rect.left}px`);
      card.style.setProperty('--my', `${event.clientY - rect.top}px`);
    });
  }
}

function initScrollDock() {
  const island = document.querySelector<HTMLElement>('[data-nav-island]');
  if (!island) return;
  const docks = Array.from(island.querySelectorAll<HTMLElement>('[data-nav-dock]'));
  if (docks.length === 0) return;

  const measure = () => {
    const wasScrolled = island.dataset.scrolled;
    const contentWidth = docks.reduce((total, dock) => total + dock.scrollWidth, 0);
    const merged = Math.min(island.parentElement?.clientWidth ?? 1240, contentWidth + 40);
    island.style.setProperty('--nav-merged-w', `${Math.ceil(merged)}px`);
    island.dataset.scrolled = wasScrolled ?? 'false';
  };

  let ticking = false;
  const update = () => {
    ticking = false;
    island.dataset.scrolled = window.scrollY > 36 ? 'true' : 'false';
  };

  measure();
  update();
  document.fonts?.ready.then(measure);
  window.addEventListener('resize', measure, { passive: true });
  window.addEventListener(
    'scroll',
    () => {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(update);
      }
    },
    { passive: true },
  );
}

initTheme();
initScrollDock();
initHeroTabs();
initLightbox();
initCommandPalette();
initSegmentsDemo();
initInteractiveBento();
initRevealAndSpotlight();
