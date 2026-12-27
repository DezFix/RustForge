<script lang="ts" module>
  // Единый набор линейных иконок 24×24 (тот же, что в макете).
  const ICONS = {
    d20: '<path d="M12 2l8.7 5v10L12 22l-8.7-5V7z"/><path d="M12 2L7.5 9.5h9zM7.5 9.5L12 17l4.5-7.5M3.3 7l4.2 2.5M20.7 7l-4.2 2.5M12 17v5M3.3 17L7.5 9.5M20.7 17l-4.2-7.5M3.3 17h17.4"/>',
    copy: '<rect x="8" y="8" width="12" height="12" rx="1.5"/><path d="M16 8V5.5c0-.8-.7-1.5-1.5-1.5h-9C4.7 4 4 4.7 4 5.5v9c0 .8.7 1.5 1.5 1.5H8"/>',
    check: '<path d="M5 12.5l4.5 4.5L19 7"/>',
    play: '<path d="M7 4.5l12.5 7.5L7 19.5z"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="1"/>',
    pause: '<rect x="6.5" y="5" width="3.5" height="14" rx=".8"/><rect x="14" y="5" width="3.5" height="14" rx=".8"/>',
    users: '<circle cx="9" cy="8" r="3.2"/><path d="M3 20c.6-3.4 3-5.5 6-5.5s5.4 2.1 6 5.5"/><circle cx="17" cy="9" r="2.4"/><path d="M16 14.6c2.5.2 4.4 2 5 4.9"/>',
    door: '<path d="M6 21V4.5C6 3.7 6.7 3 7.5 3h9c.8 0 1.5.7 1.5 1.5V21M3 21h18"/><circle cx="14.5" cy="12" r=".9" fill="currentColor"/>',
    lever: '<path d="M4 19h16M7 19v-3h10v3"/><path d="M12 16l5-11"/><circle cx="17.5" cy="4.5" r="1.8"/>',
    button: '<rect x="4" y="14" width="16" height="6" rx="1.5"/><path d="M8 14v-3a4 4 0 0 1 8 0v3"/>',
    stairs: '<path d="M3 5h5v4.5h5V14h5v4.5h3"/><path d="M20 4v7M17 8l3 3 3-3"/>',
    zone: '<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/><path d="M12 8.5v7M8.5 12h7"/>',
    plate: '<path d="M3 15l4-6h10l4 6z"/><path d="M3 15v3h18v-3M9 12h6"/>',
    paw: '<ellipse cx="12" cy="16" rx="4.5" ry="3.8"/><circle cx="6" cy="10.5" r="1.8"/><circle cx="9.5" cy="6.5" r="1.8"/><circle cx="14.5" cy="6.5" r="1.8"/><circle cx="18" cy="10.5" r="1.8"/>',
    scroll: '<path d="M7 4h11a2 2 0 0 1 2 2v1h-3M7 4a2 2 0 0 0-2 2v12a2 2 0 0 1-2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 1 2-2M8 9h6M8 13h6"/>',
    wall: '<rect x="3" y="5" width="18" height="14"/><path d="M3 9.7h18M3 14.3h18M9 5v4.7M15 5v4.7M6 9.7v4.6M12 9.7v4.6M18 9.7v4.6M9 14.3V19M15 14.3V19"/>',
    light: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8"/>',
    fog: '<path d="M7 15.5h10a3.5 3.5 0 0 0 0-7 5.5 5.5 0 0 0-10.6 1.3A2.9 2.9 0 0 0 7 15.5z"/><path d="M5 19h9M16.5 19H19"/>',
    flame: '<path d="M12 22c4 0 7-2.9 7-6.8 0-5-5-7.2-5-12.2-3 2-4 5-4 7-1-.8-2-2-2.2-3C5.6 9 5 11.5 5 15.2 5 19.1 8 22 12 22z"/>',
    select: '<path d="M5 3l14 8-6.5 1.8L9.5 19z"/>',
    hand: '<path d="M8 13V5.5a1.5 1.5 0 0 1 3 0V11M11 10V4a1.5 1.5 0 0 1 3 0v7M14 10.5V6a1.5 1.5 0 0 1 3 0v7c0 4.5-2.5 8-6.5 8-2.5 0-4-1.2-5.5-3.5L3.5 14a1.6 1.6 0 0 1 2.5-2l2 2"/>',
    ruler: '<path d="M3 16.5L16.5 3 21 7.5 7.5 21z"/><path d="M7 12.5l2 2M10 9.5l2 2M13 6.5l2 2"/>',
    height: '<path d="M12 20V5M6 11l6-6 6 6"/><path d="M5 21h14"/>',
    ping: '<circle cx="12" cy="12" r="2"/><circle cx="12" cy="12" r="5.5"/><circle cx="12" cy="12" r="9.5" stroke-dasharray="2 3"/>',
    token: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="10" r="3"/><path d="M6.5 18c1.2-2.6 3.2-4 5.5-4s4.3 1.4 5.5 4"/>',
    send: '<path d="M3.5 11.5L20.5 4l-6 16.5-3-6.5z"/><path d="M11.5 14L20.5 4"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    minus: '<path d="M5 12h14"/>',
    mask: '<path d="M4 5c5 2 11 2 16 0v7c0 5-4 8.5-8 9-4-.5-8-4-8-9z"/><path d="M7.5 10.5c1-.8 2.5-.8 3.2.3M13.3 10.8c.7-1.1 2.2-1.1 3.2-.3M9 15.5c2 1.3 4 1.3 6 0"/>',
    eye: '<path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    eyeoff: '<path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><path d="M4 20L20 4"/>',
    trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
    map: '<path d="M3 6l6-2.5 6 2.5 6-2.5v14.5L15 20.5 9 18l-6 2.5z"/><path d="M9 3.5V18M15 6v14.5"/>',
    grid: '<rect x="3" y="3" width="18" height="18"/><path d="M9 3v18M15 3v18M3 9h18M3 15h18"/>',
    fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
    close: '<path d="M6 6l12 12M18 6L6 18"/>',
    back: '<path d="M15 5l-7 7 7 7"/>',
    search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="M20 20l-4.8-4.8"/>',
    lock: '<rect x="5" y="11" width="14" height="10" rx="1.5"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    chest: '<path d="M3 11a5 5 0 0 1 5-5h8a5 5 0 0 1 5 5v8H3zM3 12h18M10 12v4h4v-4"/>',
    coins: '<ellipse cx="10" cy="6.5" rx="6" ry="3"/><path d="M4 6.5v9c0 1.7 2.7 3 6 3M4 11c0 1.7 2.7 3 6 3"/><circle cx="16" cy="15" r="5"/>',
    sound: '<path d="M3 9h4l5-4v14l-5-4H3zM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14"/>',
    quill: '<path d="M20.5 3.5C13 4.5 8 9.5 6.5 16.5L4 21l4.2-2.6C15 16.8 19.5 11.5 20.5 3.5z"/><path d="M8.5 15.5l6-6"/>',
    swords: '<path d="M4 4l11.5 11.5M20 4L8.5 15.5M13 18l5-5M6 13l5 5M3.5 20.5l3-3M20.5 20.5l-3-3"/>',
    undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H12"/>',
    redo: '<path d="M15 14l5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H12"/>',
    image: '<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 17l5-5 4 4 3-3 6 6"/><circle cx="16" cy="9" r="1.6"/>',
    pin: '<path d="M12 21s-6-6.2-6-11a6 6 0 0 1 12 0c0 4.8-6 11-6 11z"/><circle cx="12" cy="10" r="2.2"/>',
    broadcast: '<circle cx="12" cy="12" r="2"/><path d="M7.8 7.8a6 6 0 0 0 0 8.4M16.2 7.8a6 6 0 0 1 0 8.4M4.9 4.9a10 10 0 0 0 0 14.2M19.1 4.9a10 10 0 0 1 0 14.2"/>',
    edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
    download: '<path d="M12 4v11M7 10l5 5 5-5M4 20h16"/>',
    upload: '<path d="M12 20V9M7 14l5-5 5 5M4 4h16"/>',
    folder: '<path d="M3 6h7l2 2h9v11H3z"/>',
    book: '<path d="M3 4.5h6a3 3 0 0 1 3 3V21a2.3 2.3 0 0 0-2.3-2.3H3zM21 4.5h-6a3 3 0 0 0-3 3V21a2.3 2.3 0 0 1 2.3-2.3H21z"/>',
    star: '<path d="M12 3l2.6 6 6.4.6-4.8 4.3 1.4 6.3L12 17l-5.6 3.2 1.4-6.3L3 9.6l6.4-.6z"/>',
    heart: '<path d="M12 20s-7.5-4.6-7.5-10A4.3 4.3 0 0 1 12 7.4 4.3 4.3 0 0 1 19.5 10c0 5.4-7.5 10-7.5 10z"/>',
    sword: '<path d="M14.5 3H21v6.5L10 20.5 3.5 14z"/><path d="M6.5 13.5l4 4M4 20l2.5-2.5"/>',
    bow: '<path d="M5 3c8 2 14 8 16 16"/><path d="M5 3l16 16M3 21l7-7M14 5l5-2-2 5"/>',
    refresh: '<path d="M20 11a8 8 0 0 0-14.5-4.5L4 8M4 13a8 8 0 0 0 14.5 4.5L20 16"/><path d="M4 3v5h5M20 21v-5h-5"/>',
    sparkle: '<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z"/>',
    shield: '<path d="M12 3l8 3v6c0 5-3.4 8.4-8 9.5C7.4 20.4 4 17 4 12V6z"/>',
    dice: '<rect x="3.5" y="3.5" width="17" height="17" rx="3"/><circle cx="8.5" cy="8.5" r="1.2" fill="currentColor"/><circle cx="15.5" cy="15.5" r="1.2" fill="currentColor"/><circle cx="15.5" cy="8.5" r="1.2" fill="currentColor"/><circle cx="8.5" cy="15.5" r="1.2" fill="currentColor"/>',
    hourglass: '<path d="M6 3h12M6 21h12M7 3c0 5 10 5 10 9s-10 4-10 9M17 3c0 5-10 5-10 9s10 4 10 9"/>',
    up: '<path d="M12 19V5M5 12l7-7 7 7"/>',
    target: '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 1v4M12 19v4M1 12h4M19 12h4"/>',
    shapes: '<circle cx="8" cy="8" r="5"/><path d="M14 13h7v7h-7z"/>',
    tile: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 16l5-5 5 5 3-3 5 5"/>',
    pen: '<path d="M4 20l4-1L20 7l-3-3L5 16z"/>',
    bolt: '<path d="M13 2L4 14h7l-1 8 9-12h-7z"/>',
    chat: '<path d="M4 5h16v11H9l-5 4z"/>',
    bag: '<path d="M5 8h14l-1 13H6zM9 8V6a3 3 0 0 1 6 0v2"/>',
    table: '<path d="M12 2l9 5v10l-9 5-9-5V7z M12 12l9-5M12 12v10M12 12L3 7"/>',
    music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',
    box: '<path d="M3 7l9-4 9 4v10l-9 4-9-4z M3 7l9 4 9-4M12 11v10"/>',
    gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2"/>',
    chev: '<path d="M15 6l-6 6 6 6"/>',
    chevr: '<path d="M9 6l6 6-6 6"/>',
    more: '<circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/>',
    note: '<path d="M6 3h9l4 4v14H6zM14 3v5h5"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c1-4 4-6 8-6s7 2 8 6"/>',
    window: '<rect x="4" y="4" width="16" height="16"/><path d="M12 4v16M4 12h16"/>',
    text: '<path d="M5 6V4h14v2M12 4v16M9 20h6"/>',
    ellipse: '<ellipse cx="12" cy="12" rx="9" ry="6"/>',
    rect: '<rect x="4" y="6" width="16" height="12"/>',
    line: '<path d="M4 20L20 4"/>',
    cone: '<path d="M4 12L20 4v16z"/>',
    circle: '<circle cx="12" cy="12" r="8"/>',
  } as const
  export type IconName = keyof typeof ICONS
</script>

<script lang="ts">
  let { name, size = 18 }: { name: IconName; size?: number } = $props()
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true">{@html ICONS[name]}</svg>

<style>
  .icon { flex: none; }
</style>
