// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Why a transfer did not happen, in words (LVMP `data.kind`, `data.detail`, Android's reason). No imports. */

export interface Refusal {
  message: string;
  /** `data.kind` of the device's error. */
  reason?: string | null;
  detail?: string | null;
}

export const NO_AGENT = "The image has no Luzarix agent.";

const ANDROID: [RegExp, string][] = [
  [/INSTALL_FAILED_INSUFFICIENT_STORAGE/, "Not enough space on the device."],
  [/INSTALL_FAILED_(NO_MATCHING_ABIS|CPU_ABI_INCOMPATIBLE)/, "This app is built for another processor type."],
  [/INSTALL_FAILED_VERSION_DOWNGRADE/, "A newer version is already installed. Uninstall it first to go back."],
  [/INSTALL_(FAILED_UPDATE_INCOMPATIBLE|PARSE_FAILED_INCONSISTENT_CERTIFICATES)/, "It is signed with another key than the installed app. Uninstall that one first."],
  [/INSTALL_FAILED_OLDER_SDK/, "This app needs a newer Android than the device has."],
  [/INSTALL_FAILED_MISSING_SPLIT/, "This app comes in several APKs: drop base.apk and its split_*.apk files together."],
  [/INSTALL_(PARSE_FAILED|FAILED_INVALID_APK)/, "The file is broken or is not an app."],
];

export function inWords(refusal: Refusal): string {
  const { message, reason, detail } = refusal;
  if (detail === "no_agent") return NO_AGENT;
  if (detail === "old_image") return "This device's image is too old for this. Use a newer image.";
  if (detail === "archive") return ".apks, .xapk and .apkm archives are not supported yet.";
  if (detail === "not_apk") return "The file is broken or is not an app.";
  if (detail === "cancelled") return "Cancelled.";
  if (detail === "refused") {
    const known = ANDROID.find(([pattern]) => pattern.test(message));
    return known ? known[1] : `Android refused the app: ${message}`;
  }
  if (reason === "resource") return "Not enough space on the device.";
  if (reason === "busy") return "Another transfer is running.";
  if (reason === "guest_unavailable") return "Android is not ready yet.";
  return message;
}
