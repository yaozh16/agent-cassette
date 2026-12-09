// 主导航与对象页签共享线性 SVG 图标，名称由调用方提供可见文本。
const icons = {
  model: (
    <>
      <rect x="5" y="5" width="14" height="14" rx="2" />
      <path d="M9 1v4m6-4v4M9 19v4m6-4v4M1 9h4m-4 6h4m14-6h4m-4 6h4" />
      <path d="M9 9h6v6H9z" />
    </>
  ),
  tools: (
    <>
      <path d="M14 6a5 5 0 0 0-6 6L3 17a3 3 0 0 0 4 4l5-5a5 5 0 0 0 6-6l-3 3-4-4 3-3Z" />
    </>
  ),
  add: <path d="M12 4v16M4 12h16" />,
  record: <circle cx="12" cy="12" r="7" />,
  play: <path d="m8 4 12 8-12 8V4Z" />,
  config: (
    <>
      <path d="m9 3-.6 2.3-2 1.2L4 6l-2 3.5 1.8 1.7v2L2 15l2 3.5 2.4-.5 2 1.2L9 22h4l.6-2.8 2-1.2 2.4.5 2-3.5-1.8-1.8v-2L20 9.5 18 6l-2.4.5-2-1.2L13 3Z" />
      <circle cx="11" cy="12.5" r="3" />
    </>
  ),
  help: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M9 9a3 3 0 0 1 6 0c0 2-3 2-3 4M12 17h.01" />
    </>
  ),
  profile: (
    <>
      <path d="M4 20V4M4 20h16M8 16v-5M12 16V7M16 16v-8" />
    </>
  ),
  overview: (
    <>
      <path d="M4 13h6V4H4v9Z" />
      <path d="M14 20h6V11h-6v9Z" />
      <path d="M4 20h6v-3H4v3Z" />
      <path d="M14 7h6V4h-6v3Z" />
    </>
  ),
  upstreams: (
    <>
      <circle cx="6" cy="12" r="3" />
      <circle cx="18" cy="6" r="3" />
      <circle cx="18" cy="18" r="3" />
      <path d="m8.6 10.5 6.8-3M8.6 13.5l6.8 3" />
    </>
  ),
  scripts: (
    <>
      <path d="M5 3h10l4 4v14H5V3Z" />
      <path d="M14 3v5h5M8 13h8M8 17h6" />
    </>
  ),
  telemetry: (
    <>
      <path d="M3 12h4l2-6 4 12 2-6h6" />
      <path d="M4 21h16" />
    </>
  ),
  governance: (
    <>
      <path d="M12 3 4 7v5c0 5 3.4 8 8 9 4.6-1 8-4 8-9V7l-8-4Z" />
      <path d="m9 12 2 2 4-4" />
    </>
  ),
};

export default function Icon({ name }) {
  return (
    <svg
      className="nav-icon"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {icons[name]}
    </svg>
  );
}
