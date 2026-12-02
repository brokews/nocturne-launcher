import type { SVGProps } from "react";

export type IconName =
  | "home"
  | "layers"
  | "book"
  | "users"
  | "shirt"
  | "user"
  | "archive"
  | "terminal"
  | "gear"
  | "play"
  | "stop"
  | "plus"
  | "trash"
  | "refresh"
  | "search"
  | "check"
  | "x"
  | "alert"
  | "chevron"
  | "external"
  | "download"
  | "upload"
  | "folder"
  | "pencil"
  | "copy"
  | "moon"
  | "sun"
  | "memory"
  | "cpu"
  | "shield"
  | "save"
  | "rotate"
  | "info"
  | "sparkle"
  | "server";

const PATHS: Record<IconName, string> = {
  home: "M4 11.5 12 4l8 7.5M6.5 10v9.5h4V14h3v5.5h4V10",
  layers: "M12 3.5 21 8l-9 4.5L3 8l9-4.5ZM3 12l9 4.5 9-4.5M3 16l9 4.5 9-4.5",
  book: "M5 4.5h6a3 3 0 0 1 3 3V20a2.5 2.5 0 0 0-2.5-2H5V4.5ZM19 4.5h-3a3 3 0 0 0-3 3V20a2.5 2.5 0 0 1 2.5-2H19V4.5Z",
  users: "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20c0-3.6 2.9-5.5 6.5-5.5s6.5 1.9 6.5 5.5M17 5.2a3.3 3.3 0 0 1 0 6.4M18.5 14.4c2 .5 3.3 2 3.3 4.4",
  shirt: "M8.5 4 5 6.5 3 11l3 1.5V20h12v-7.5L21 11l-2-4.5L15.5 4l-1.2 2.2h-4.6L8.5 4Z",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM4.5 20.5c0-4 3.4-6 7.5-6s7.5 2 7.5 6",
  archive: "M3 7h18v3H3V7Zm1.5 3V20h15V10M9.5 13.5h5",
  terminal: "M3.5 5h17v14h-17V5Zm3 4.5 3 2.5-3 2.5M12 16h4.5",
  gear: "M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z M12 2.8l1.2 2.3 2.6-.5.7 2.5 2.3 1.2-1 2.4 1 2.4-2.3 1.2-.7 2.5-2.6-.5L12 21.2l-1.2-2.3-2.6.5-.7-2.5-2.3-1.2 1-2.4-1-2.4 2.3-1.2.7-2.5 2.6.5L12 2.8Z",
  play: "M8.5 5.5 19 12 8.5 18.5v-13Z",
  stop: "M6.5 6.5h11v11h-11z",
  plus: "M12 5v14M5 12h14",
  trash: "M4.5 7h15M9 7V4.5h6V7M6.5 7l1 12.5h9L17.5 7M10 11v5M14 11v5",
  refresh: "M20 12a8 8 0 1 1-2.6-5.9M20 4v4.5h-4.5",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm5.5-1.5L21 21",
  check: "M5 12.5 10 17.5 19.5 7",
  x: "M6 6l12 12M18 6 6 18",
  alert: "M12 4 21 19.5H3L12 4Zm0 5.5v5M12 17.2h.01",
  chevron: "M6 9.5 12 15.5 18 9.5",
  external: "M14 4h6v6M20 4l-9 9M18 14v5.5H4.5V6H10",
  download: "M12 3.5v11M7.5 10.5 12 15l4.5-4.5M4.5 19.5h15",
  upload: "M12 20.5v-11M7.5 13.5 12 9l4.5 4.5M4.5 4.5h15",
  folder: "M3.5 6.5h6l2 2.5h9v10.5h-17V6.5Z",
  pencil: "M4.5 19.5h4L20 8a2.1 2.1 0 0 0-3-3L5.5 16.5l-1 3ZM15.5 6.5l2 2",
  copy: "M9 9h11v11H9V9ZM5 15H4V4h11v1",
  moon: "M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z",
  sun: "M12 16.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9ZM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.2 5.2l1.4 1.4M17.4 17.4l1.4 1.4M18.8 5.2l-1.4 1.4M6.6 17.4l-1.4 1.4",
  memory: "M6 7h12v10H6V7Zm-3 3h3M3 14h3m12-4h3m-3 4h3M9 4v3m6-3v3M9 17v3m6-3v3",
  cpu: "M8 8h8v8H8V8Zm-3 2h3M3 14h3m11-4h4m-4 4h4M10 3v4m4-4v4M10 17v4m4-4v4",
  shield: "M12 3.5 19.5 6v6c0 4.2-3.2 7.4-7.5 9-4.3-1.6-7.5-4.8-7.5-9V6L12 3.5Z",
  save: "M5 4.5h11L19.5 8v11.5h-15V4.5Zm3 0v5h7v-5M8 15.5h8",
  rotate: "M4 12a8 8 0 0 1 13.7-5.6M20 12a8 8 0 0 1-13.7 5.6M17.5 3v3.6h-3.6M6.5 21v-3.6h3.6",
  info: "M12 20.5a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17Zm0-12.2h.01M12 11v5.5",
  sparkle: "M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9L12 3.5ZM18.5 16l.9 2.1 2.1.9-2.1.9-.9 2.1-.9-2.1-2.1-.9 2.1-.9.9-2.1Z",
  server: "M4 5h16v5H4zM4 14h16v5H4zM7 7.5h.01M7 16.5h.01M11 7.5h6M11 16.5h6",
};

interface IconProps extends Omit<SVGProps<SVGSVGElement>, "name"> {
  name: IconName;
  size?: number;
}

export function Icon({ name, size = 18, ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...rest}
    >
      <path d={PATHS[name]} />
    </svg>
  );
}

export default Icon;
