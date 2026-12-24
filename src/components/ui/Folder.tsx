import type { CSSProperties } from "react";

interface Props {
  /** Fill colour; leave out for a plain paper folder. */
  color?: string;
  open?: boolean;
  size?: "md" | "lg" | "xl";
  /** Colours of the sheets inside. */
  sheets?: string[];
  /** Written on the front. */
  count?: number;
  /** Order in a row, so a row of folders closes one after another. */
  index?: number;
}

const TILT = [-7, 6, -2];
const SHIFT = ["-7%", "8%", "0%"]; // only the extra-large folder fans its sheets out

/** The folder from the landing page. A picture: say what it means in text next to it. */
export function Folder({ color, open = false, size = "md", sheets = ["#FFFCF4", "#FFFCF4"], count, index = 0 }: Props) {
  const style = { "--d": `${index * 40}ms`, ...(color && { "--c": color }) } as CSSProperties;
  return (
    <div className={`folder ${open ? "open" : ""} ${size} ${color ? "" : "plain"}`} style={style} aria-hidden>
      <span className="folder-back" />
      {sheets.map((sheet, i) => (
        <span
          key={i}
          className="folder-sheet"
          style={{ "--s": sheet, "--r": `${TILT[i % 3]}deg`, "--x": SHIFT[i % 3] } as CSSProperties}
        />
      ))}
      <span className="folder-front font-bold tabular-nums">
        {count !== undefined && <span className={color ? "" : "text-ink"}>{count.toLocaleString()}</span>}
      </span>
    </div>
  );
}
