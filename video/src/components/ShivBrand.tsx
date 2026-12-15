import React from 'react';

export const ShivMark: React.FC<{size?: number; style?: React.CSSProperties}> = ({
  size = 96,
  style,
}) => (
  <svg
    viewBox="0 0 120 120"
    width={size}
    height={size}
    style={style}
    role="img"
    aria-label="Shiv mark"
  >
    <defs>
      <mask id="shiv-mark-bands" maskUnits="userSpaceOnUse" x="0" y="0" width="120" height="120">
        <rect width="120" height="120" fill="#fff" />
        <polygon points="50,77 70,72 70,77 50,82" fill="#000" />
        <polygon points="50,91 70,86 70,91 50,96" fill="#000" />
        <polygon points="50,105 70,100 70,105 50,110" fill="#000" />
      </mask>
    </defs>
    <g transform="rotate(40 60 60)">
      <polygon points="58,4 70,40 67,64 51,64 50,30" fill="#EDE6D6" />
      <polygon points="58,4 59,64 51,64 50,30" fill="#BFB7A4" />
      <rect x="50" y="69" width="20" height="46" rx="3" fill="#C9A44C" mask="url(#shiv-mark-bands)" />
    </g>
  </svg>
);

export const ShivWordmark: React.FC<{width?: number; style?: React.CSSProperties}> = ({
  width = 360,
  style,
}) => (
  <svg
    viewBox="0 0 2339 1043"
    width={width}
    height={Math.round((width * 1043) / 2339)}
    style={style}
    role="img"
    aria-label="Shiv"
  >
    <g fill="#EDE6D6">
      <path d="M0 763.5V663.5H134V722.5L167 755.5H374L408 721.5V605.5L375 572.5H110L2 464.5V279.5L110 171.5H426L534 279.5V380.5H400V320.5L367 287.5H169L136 320.5V423.5L169 456.5H434L542 564.5V761.5L432 871.5H108Z" />
      <path d="M672 171.5H808V464.5H1104V171.5H1240V871.5H1104V580.5H808V871.5H672Z" />
      <path d="M1708.3 171.5H1848.3L2022.3 709.5H2024.3L2198.3 171.5H2338.3L2089.3 871.5H1957.3Z" />
    </g>
    <g transform="translate(1312.0 0) scale(10.430)">
      <defs>
        <mask id="shiv-wb" maskUnits="userSpaceOnUse" x="0" y="0" width="30" height="100">
          <rect width="30" height="100" fill="#fff" />
          <polygon points="7,71 23,67 23,71 7,75" fill="#000" />
          <polygon points="7,83 23,79 23,83 7,87" fill="#000" />
        </mask>
      </defs>
      <polygon points="15,0 24,34 22,60 8,60 7,26" fill="#EDE6D6" />
      <polygon points="15,0 15,60 8,60 7,26" fill="#BFB7A4" />
      <rect x="7" y="64" width="16" height="36" rx="2" fill="#C9A44C" mask="url(#shiv-wb)" />
    </g>
  </svg>
);
