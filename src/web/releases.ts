/** Reading AnyGear's GitHub releases for the download page. */

export const RELEASES_API = "https://api.github.com/repos/Darthness2/anygear/releases?per_page=10";
export const RELEASES_PAGE = "https://github.com/Darthness2/anygear/releases";

export type Platform = "windows" | "macos" | "linux";

export interface ReleaseAsset {
  name: string;
  size: number;
  browser_download_url: string;
}

export interface Release {
  tag_name: string;
  name: string | null;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  html_url: string;
  assets: ReleaseAsset[];
}

export interface Download {
  platform: Platform;
  label: string;
  /** The file most people on this platform should pick. */
  recommended: boolean;
  url: string;
  size: number;
  fileName: string;
}

const RULES: { test: RegExp; platform: Platform; label: string; recommended: boolean }[] = [
  { test: /_x64-setup\.exe$/i, platform: "windows", label: "Installer for Windows (64-bit)", recommended: true },
  { test: /\.msi$/i, platform: "windows", label: "MSI package for IT deployment", recommended: false },
  { test: /_aarch64\.dmg$/i, platform: "macos", label: "Mac with Apple silicon", recommended: true },
  { test: /_x64\.dmg$/i, platform: "macos", label: "Mac with Intel processor", recommended: false },
  { test: /\.AppImage$/i, platform: "linux", label: "AppImage, runs on most distributions", recommended: true },
  { test: /\.deb$/i, platform: "linux", label: "Debian and Ubuntu (.deb)", recommended: false },
  { test: /\.rpm$/i, platform: "linux", label: "Fedora and openSUSE (.rpm)", recommended: false },
];

/** What a release file is for, or null for files people don't download (signatures, update archives). */
export function classifyAsset(asset: ReleaseAsset): Download | null {
  const rule = RULES.find((r) => r.test.test(asset.name));
  if (!rule) return null;
  return {
    platform: rule.platform,
    label: rule.label,
    recommended: rule.recommended,
    url: asset.browser_download_url,
    size: asset.size,
    fileName: asset.name,
  };
}

/**
 * The newest published release that has at least one installer. Drafts are never shown, and a
 * release marked as a pre-release is passed over while a full one exists: that is how a bad
 * release is pulled back (RELEASING.md), since the app's updater skips pre-releases too.
 */
export function pickRelease(releases: Release[]): Release | null {
  const usable = releases.filter((r) => !r.draft && r.assets.some((a) => classifyAsset(a) !== null));
  return usable.find((r) => !r.prerelease) ?? usable[0] ?? null;
}

export function downloadsFor(release: Release): Download[] {
  return release.assets
    .map(classifyAsset)
    .filter((d): d is Download => d !== null)
    .sort((a, b) => Number(b.recommended) - Number(a.recommended));
}

/** The visitor's platform from what the browser reports, or null for phones and unknowns. */
export function detectPlatform(userAgent: string, uaPlatform?: string): Platform | null {
  const hint = (uaPlatform ?? "").toLowerCase();
  if (hint.includes("win")) return "windows";
  if (hint.includes("mac")) return "macos";
  if (hint.includes("linux") || hint.includes("chrome os")) return hint.includes("chrome os") ? null : "linux";
  if (/android|iphone|ipad/i.test(userAgent)) return null;
  if (/windows/i.test(userAgent)) return "windows";
  if (/mac os x|macintosh/i.test(userAgent)) return "macos";
  if (/linux|x11/i.test(userAgent)) return "linux";
  return null;
}

export function versionOf(release: Release): string {
  return release.tag_name.replace(/^v/, "");
}

export function formatSize(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const PLATFORM_NAMES: Record<Platform, string> = {
  windows: "Windows",
  macos: "macOS",
  linux: "Linux",
};
