<!-- Пейзаж-панорама: сумерки, горы, башня с огнём. Используется на главной мастера и на входе игрока. -->
<svg viewBox="0 0 1200 400" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs>
    <linearGradient id="vista-sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#0e1220" /><stop offset=".55" stop-color="#3a2830" />
      <stop offset=".85" stop-color="#8a4a2a" /><stop offset="1" stop-color="#c06a30" />
    </linearGradient>
    <linearGradient id="vista-mist" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#c06a30" stop-opacity="0" /><stop offset="1" stop-color="#e0a070" stop-opacity=".35" />
    </linearGradient>
  </defs>
  <rect width="1200" height="400" fill="url(#vista-sky)" />
  <g fill="#f3e7cd">
    <circle cx="120" cy="40" r="1.2" /><circle cx="300" cy="70" r="1" /><circle cx="460" cy="30" r="1.4" />
    <circle cx="700" cy="55" r="1" /><circle cx="1000" cy="35" r="1.3" /><circle cx="1110" cy="90" r="1" /><circle cx="560" cy="100" r=".9" />
  </g>
  <circle cx="930" cy="95" r="38" fill="#f3e2b8" /><circle cx="945" cy="88" r="36" fill="#3a2830" opacity=".25" />
  <path d="M0 270 L90 200 160 235 260 150 330 205 420 130 520 210 600 170 700 230 790 160 880 215 980 140 1080 210 1200 170 V400 H0z" fill="#2e2430" opacity=".9" />
  <rect y="220" width="1200" height="120" fill="url(#vista-mist)" />
  <path d="M0 310 L120 260 220 290 330 240 450 285 560 250 680 300 800 255 930 295 1050 260 1200 290 V400 H0z" fill="#1b1519" />
  <g fill="#0f0b0d">
    <rect x="760" y="150" width="34" height="130" /><path d="M752 152 L777 105 L802 152z" /><rect x="740" y="250" width="80" height="40" />
  </g>
  <rect x="773" y="185" width="7" height="12" fill="#ffb24a" /><circle cx="776" cy="191" r="18" fill="#ffb24a" opacity=".18" />
  <path d="M0 350 Q200 320 400 345 T800 340 T1200 335 V400 H0z" fill="#0b0809" />
  <g fill="#0b0809">
    <path d="M60 350l14-50 14 50z" /><path d="M90 352l10-36 10 36z" /><path d="M1100 345l16-56 16 56z" /><path d="M1135 348l11-40 11 40z" />
  </g>
</svg>

<style>
  svg { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
</style>
