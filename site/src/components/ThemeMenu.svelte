<script lang="ts">
  import { onMount } from 'svelte';
  import {
    applyColorMode,
    applyThemeId,
    readStoredMode,
    readStoredTheme,
    setDocumentTheme,
    THEME_OPTIONS,
    THEME_SYNC_EVENT,
    type ColorMode,
    type ThemeId,
  } from '../lib/theme';
  import styles from './ThemeMenu.module.css';

  let open = $state(false);
  let committedTheme = $state<ThemeId>('brass-noir');
  let hoveredTheme = $state<ThemeId | null>(null);
  let mode = $state<ColorMode>('system');
  let rootEl: HTMLDivElement | undefined = $state();
  let triggerEl: HTMLButtonElement | undefined = $state();
  let popoverEl: HTMLDivElement | undefined = $state();

  const activeThemeOption = $derived(
    THEME_OPTIONS.find((t) => t.id === (hoveredTheme ?? committedTheme)) ?? THEME_OPTIONS[0],
  );

  onMount(() => {
    committedTheme = readStoredTheme();
    mode = readStoredMode();

    const onSync = (event: Event) => {
      const detail = (event as CustomEvent<{ mode?: ColorMode; theme?: ThemeId }>).detail;
      if (detail?.theme && detail.theme !== committedTheme) {
        committedTheme = detail.theme;
      }
      if (detail?.mode && detail.mode !== mode) {
        mode = detail.mode;
      }
    };

    const onDocPointerDown = (event: PointerEvent) => {
      if (open && rootEl && !rootEl.contains(event.target as Node)) {
        closeMenu();
      }
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (open && event.key === 'Escape') {
        closeMenu();
        triggerEl?.focus();
      }
    };

    window.addEventListener(THEME_SYNC_EVENT, onSync);
    document.addEventListener('pointerdown', onDocPointerDown);
    document.addEventListener('keydown', onKeyDown);

    return () => {
      window.removeEventListener(THEME_SYNC_EVENT, onSync);
      document.removeEventListener('pointerdown', onDocPointerDown);
      document.removeEventListener('keydown', onKeyDown);
      if (hoveredTheme) {
        setDocumentTheme(committedTheme);
      }
    };
  });

  function closeMenu() {
    if (hoveredTheme !== null) {
      hoveredTheme = null;
      setDocumentTheme(committedTheme);
    }
    open = false;
  }

  function toggleMenu() {
    if (open) {
      closeMenu();
    } else {
      open = true;
      queueMicrotask(() => {
        popoverEl?.focus();
      });
    }
  }

  function handleFocusOut(event: FocusEvent) {
    if (!open) return;
    const nextTarget = event.relatedTarget as Node | null;
    if (nextTarget && rootEl && !rootEl.contains(nextTarget)) {
      closeMenu();
    }
  }

  function previewTheme(theme: ThemeId) {
    hoveredTheme = theme;
    setDocumentTheme(theme);
  }

  function clearPreview() {
    if (hoveredTheme !== null) {
      hoveredTheme = null;
      setDocumentTheme(committedTheme);
    }
  }

  function selectTheme(theme: ThemeId) {
    committedTheme = theme;
    hoveredTheme = null;
    applyThemeId(theme);
  }

  function selectMode(next: ColorMode) {
    mode = next;
    applyColorMode(next);
  }
</script>

<div class={styles.root} bind:this={rootEl} onfocusout={handleFocusOut}>
  <button
    type="button"
    bind:this={triggerEl}
    class={styles.trigger}
    aria-label="Theme and color mode"
    aria-haspopup="dialog"
    aria-expanded={open}
    title={`Theme: ${activeThemeOption.label}`}
    onclick={toggleMenu}
  >
    <span class={styles.triggerDot} style={`background-color: ${activeThemeOption.accentHex}`}></span>
    <span class={styles.triggerLabel}>{activeThemeOption.label}</span>
    <svg class={styles.chevron} viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
      <path
        d="M4 6l4 4 4-4"
        fill="none"
        stroke="currentColor"
        stroke-width="1.6"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </button>

  {#if open}
    <div
      bind:this={popoverEl}
      class={styles.popover}
      role="dialog"
      tabindex="-1"
      aria-label="Theme switcher"
      onpointerleave={clearPreview}
    >
      <div class={styles.section}>
        <span class={styles.sectionLabel}>Color mode</span>
        <div class={styles.modeRow} role="group" aria-label="Color mode">
          {#each (['light', 'system', 'dark'] as const) as opt}
            <button
              type="button"
              class={styles.modeBtn}
              aria-pressed={mode === opt}
              onclick={() => selectMode(opt)}
            >
              {opt === 'system' ? 'Auto' : opt === 'light' ? 'Light' : 'Dark'}
            </button>
          {/each}
        </div>
      </div>

      <div class={styles.section}>
        <span class={styles.sectionLabel}>Theme</span>
        <div class={styles.themeList} role="group" aria-label="Site themes">
          {#each THEME_OPTIONS as theme (theme.id)}
            {@const isSelected = committedTheme === theme.id}
            <button
              type="button"
              class={styles.themeItem}
              aria-pressed={isSelected}
              onpointerenter={() => previewTheme(theme.id)}
              onfocus={() => previewTheme(theme.id)}
              onblur={clearPreview}
              onclick={() => selectTheme(theme.id)}
            >
              <span class={styles.swatch} style={`background-color: ${theme.accentHex}`}></span>
              <span class={styles.themeName}>{theme.label}</span>
              {#if isSelected}
                <svg class={styles.check} viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
                  <path
                    d="M3.5 8.5 6.5 11.5 12.5 5"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.8"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  />
                </svg>
              {/if}
            </button>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</div>
