/** The file-type colours (DESIGN.md 2.4). Fills only: the type's name is always written next to them. */
const TYPE_COLORS: Record<string, string> = {
  Images: "#FF9ECF",
  Documents: "#8FB4FF",
  Installers: "#C98B6B",
  Videos: "#FF6A2B",
  Code: "#7A8296",
  Archives: "#B9A4FF",
  Audio: "#D4FF3A",
  Spreadsheets: "#5FD3A0",
  Presentations: "#FFC53D",
  Other: "#D9CFC0",
};

export const typeColor = (category: string) => TYPE_COLORS[category] ?? TYPE_COLORS.Other;
